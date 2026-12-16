use std::collections::HashMap;

use serde::{Deserialize, Serialize};
use yep_device::{BoxRect, Frame};

/// Inclusive RGB color range (`0..=255` per channel).
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct ColorRange {
    pub r_min: u8,
    pub r_max: u8,
    pub g_min: u8,
    pub g_max: u8,
    pub b_min: u8,
    pub b_max: u8,
}

impl ColorRange {
    pub fn rgb(r: (u8, u8), g: (u8, u8), b: (u8, u8)) -> Self {
        Self {
            r_min: r.0,
            r_max: r.1,
            g_min: g.0,
            g_max: g.1,
            b_min: b.0,
            b_max: b.1,
        }
    }

    #[inline]
    pub fn contains(&self, r: u8, g: u8, b: u8) -> bool {
        r >= self.r_min
            && r <= self.r_max
            && g >= self.g_min
            && g <= self.g_max
            && b >= self.b_min
            && b <= self.b_max
    }
}

/// Compute the ratio `[0.0, 1.0]` of pixels inside `region` that fall within `range`.
pub fn color_ratio(frame: &Frame, region: BoxRect, range: ColorRange) -> f32 {
    if frame.width == 0 || frame.height == 0 {
        return 0.0;
    }
    let (px, py, pw, ph) = region.to_pixels(frame.width, frame.height);
    let x0 = (px.max(0.0) as usize).min(frame.width as usize);
    let y0 = (py.max(0.0) as usize).min(frame.height as usize);
    let x1 = ((px + pw).ceil().max(0.0) as usize).min(frame.width as usize);
    let y1 = ((py + ph).ceil().max(0.0) as usize).min(frame.height as usize);

    if x1 <= x0 || y1 <= y0 {
        return 0.0;
    }

    let fw = frame.width as usize;
    let mut matched = 0usize;
    let mut total = 0usize;
    for y in y0..y1 {
        let row = y * fw;
        for x in x0..x1 {
            let idx = (row + x) * 4;
            if range.contains(frame.rgba[idx], frame.rgba[idx + 1], frame.rgba[idx + 2]) {
                matched += 1;
            }
            total += 1;
        }
    }

    if total == 0 {
        0.0
    } else {
        matched as f32 / total as f32
    }
}

/// Find the normalized bounding box of all pixels matching `range` within `region` (or full frame).
pub fn find_color_bounds(
    frame: &Frame,
    region: Option<BoxRect>,
    range: ColorRange,
) -> Option<BoxRect> {
    if frame.width == 0 || frame.height == 0 {
        return None;
    }
    let (x0, y0, x1, y1) = match region {
        Some(r) => {
            let (px, py, pw, ph) = r.to_pixels(frame.width, frame.height);
            (
                (px.max(0.0) as usize).min(frame.width as usize),
                (py.max(0.0) as usize).min(frame.height as usize),
                ((px + pw).ceil().max(0.0) as usize).min(frame.width as usize),
                ((py + ph).ceil().max(0.0) as usize).min(frame.height as usize),
            )
        }
        None => (0, 0, frame.width as usize, frame.height as usize),
    };

    let fw = frame.width as usize;
    let mut min_x = usize::MAX;
    let mut min_y = usize::MAX;
    let mut max_x = 0usize;
    let mut max_y = 0usize;
    let mut found = false;

    for y in y0..y1 {
        let row = y * fw;
        for x in x0..x1 {
            let idx = (row + x) * 4;
            if range.contains(frame.rgba[idx], frame.rgba[idx + 1], frame.rgba[idx + 2]) {
                found = true;
                if x < min_x {
                    min_x = x;
                }
                if y < min_y {
                    min_y = y;
                }
                if x > max_x {
                    max_x = x;
                }
                if y > max_y {
                    max_y = y;
                }
            }
        }
    }

    if !found {
        return None;
    }

    Some(BoxRect::from_pixels(
        min_x as f32,
        min_y as f32,
        (max_x - min_x + 1) as f32,
        (max_y - min_y + 1) as f32,
        frame.width,
        frame.height,
    ))
}

/// A named color probe with an optional sub-rectangle `[x0, y0, x1, y1]` inside each cell (`0..1`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ColorProbe {
    pub name: String,
    pub range: ColorRange,
    /// Optional cell-local normalized sub-rect `[x0, y0, x1, y1]`, defaults to `[0.0, 0.0, 1.0, 1.0]`.
    #[serde(default = "default_sub_rect")]
    pub sub_rect: [f32; 4],
}

fn default_sub_rect() -> [f32; 4] {
    [0.0, 0.0, 1.0, 1.0]
}

/// Sample a `rows x cols` grid inside `grid_box` against a set of color probes in a single fast pass.
/// Returns `rows * cols` maps (row-major) mapping `probe.name -> matched pixel ratio (0.0..=1.0)`.
pub fn sample_grid(
    frame: &Frame,
    grid_box: BoxRect,
    rows: usize,
    cols: usize,
    probes: &[ColorProbe],
) -> Vec<HashMap<String, f32>> {
    if rows == 0 || cols == 0 || frame.width == 0 || frame.height == 0 {
        return Vec::new();
    }

    let (gx, gy, gw, gh) = grid_box.to_pixels(frame.width, frame.height);
    let cell_w = gw / cols as f32;
    let cell_h = gh / rows as f32;
    let fw = frame.width as usize;
    let fh = frame.height as usize;

    let mut out = Vec::with_capacity(rows * cols);
    for r in 0..rows {
        let cy0 = gy + r as f32 * cell_h;
        for c in 0..cols {
            let cx0 = gx + c as f32 * cell_w;
            let mut map = HashMap::with_capacity(probes.len());
            for probe in probes {
                let [sx0, sy0, sx1, sy1] = probe.sub_rect;
                let px0 = ((cx0 + sx0 * cell_w).floor().max(0.0) as usize).min(fw);
                let py0 = ((cy0 + sy0 * cell_h).floor().max(0.0) as usize).min(fh);
                let px1 = ((cx0 + sx1 * cell_w).ceil().max(0.0) as usize).min(fw);
                let py1 = ((cy0 + sy1 * cell_h).ceil().max(0.0) as usize).min(fh);

                let mut matched = 0usize;
                let mut total = 0usize;
                for y in py0..py1 {
                    let row = y * fw;
                    for x in px0..px1 {
                        let idx = (row + x) * 4;
                        if probe.range.contains(
                            frame.rgba[idx],
                            frame.rgba[idx + 1],
                            frame.rgba[idx + 2],
                        ) {
                            matched += 1;
                        }
                        total += 1;
                    }
                }
                let ratio = if total == 0 {
                    0.0
                } else {
                    matched as f32 / total as f32
                };
                map.insert(probe.name.clone(), ratio);
            }
            out.push(map);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn computes_color_ratio_in_region() {
        let frame = Frame::solid(100, 100, [220, 40, 40, 255]);
        let ratio = color_ratio(
            &frame,
            BoxRect::normalized(0.0, 0.0, 1.0, 1.0),
            ColorRange::rgb((200, 255), (0, 80), (0, 80)),
        );
        assert!((ratio - 1.0).abs() < 1e-6);
    }
}
