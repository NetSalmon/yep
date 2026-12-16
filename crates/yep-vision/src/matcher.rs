use image::imageops::FilterType;
use serde::{Deserialize, Serialize};
use yep_device::{BoxRect, Frame};

use crate::TemplateFeature;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MatchOptions {
    /// Minimum normalized similarity score in `[0.0, 1.0]` (default `0.85`).
    pub threshold: f32,
    /// Optional normalized search ROI. If `None`, searches the full frame.
    pub region: Option<BoxRect>,
    /// Maximum number of matches to return (for `find_all`).
    pub max_results: usize,
    /// IoU overlap threshold for Non-Maximum Suppression.
    pub nms_iou: f32,
}

impl Default for MatchOptions {
    fn default() -> Self {
        Self {
            threshold: 0.85,
            region: None,
            max_results: 16,
            nms_iou: 0.4,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MatchResult {
    pub name: String,
    pub rect: BoxRect,
    pub score: f32,
}

/// Resolution-adaptive pure-Rust template matching using ZNCC (with L1 fallback for flat templates).
pub fn match_template(
    frame: &Frame,
    feature: &TemplateFeature,
    opts: &MatchOptions,
) -> Vec<MatchResult> {
    if frame.width == 0 || frame.height == 0 {
        return Vec::new();
    }

    // Scale template if current frame resolution differs from reference resolution.
    let scale_x = frame.width as f32 / feature.ref_width.max(1) as f32;
    let scale_y = frame.height as f32 / feature.ref_height.max(1) as f32;
    let scaled_w = ((feature.image.width() as f32 * scale_x).round() as u32).max(1);
    let scaled_h = ((feature.image.height() as f32 * scale_y).round() as u32).max(1);

    let tpl_img = if scaled_w == feature.image.width() && scaled_h == feature.image.height() {
        feature.image.clone()
    } else {
        image::imageops::resize(&feature.image, scaled_w, scaled_h, FilterType::Triangle)
    };

    let tw = tpl_img.width() as usize;
    let th = tpl_img.height() as usize;

    // Determine search ROI in pixels.
    let (rx, ry, rw, rh) = match opts.region {
        Some(r) => {
            let (px, py, pw, ph) = r.to_pixels(frame.width, frame.height);
            let x0 = (px.max(0.0) as usize).min(frame.width as usize);
            let y0 = (py.max(0.0) as usize).min(frame.height as usize);
            let w0 = (pw.max(0.0).ceil() as usize).min(frame.width as usize - x0);
            let h0 = (ph.max(0.0).ceil() as usize).min(frame.height as usize - y0);
            (x0, y0, w0, h0)
        }
        None => (0, 0, frame.width as usize, frame.height as usize),
    };

    if rw < tw || rh < th {
        return Vec::new();
    }

    // Convert template to grayscale luminance.
    let mut tpl_gray = Vec::with_capacity(tw * th);
    for px in tpl_img.pixels() {
        tpl_gray.push(rgb_to_luma(px[0], px[1], px[2]));
    }
    let n = tpl_gray.len() as f32;
    let tpl_mean = tpl_gray.iter().sum::<f32>() / n;
    let mut tpl_centered = Vec::with_capacity(tpl_gray.len());
    let mut tpl_var = 0.0f32;
    for &v in &tpl_gray {
        let d = v - tpl_mean;
        tpl_centered.push(d);
        tpl_var += d * d;
    }
    let is_flat = tpl_var < 1e-2;
    let tpl_norm = tpl_var.sqrt();

    // Extract ROI grayscale once.
    let fw = frame.width as usize;
    let mut roi_gray = Vec::with_capacity(rw * rh);
    for y in ry..(ry + rh) {
        let row_start = (y * fw + rx) * 4;
        for x in 0..rw {
            let i = row_start + x * 4;
            roi_gray.push(rgb_to_luma(
                frame.rgba[i],
                frame.rgba[i + 1],
                frame.rgba[i + 2],
            ));
        }
    }

    let max_x = rw - tw;
    let max_y = rh - th;

    // Coarse-to-fine stride for large ROIs to keep pure-Rust matching snappy.
    let stride = if max_x * max_y > 40_000 && tw >= 12 && th >= 12 {
        2usize
    } else {
        1usize
    };

    let score_at = |ox: usize, oy: usize| -> f32 {
        if is_flat {
            // Fallback for uniform-color templates: normalized L1 similarity.
            let mut abs_diff = 0.0f32;
            for ty in 0..th {
                let r_row = (oy + ty) * rw + ox;
                let t_row = ty * tw;
                for tx in 0..tw {
                    abs_diff += (roi_gray[r_row + tx] - tpl_gray[t_row + tx]).abs();
                }
            }
            (1.0 - abs_diff / (n * 255.0)).clamp(0.0, 1.0)
        } else {
            let mut sum = 0.0f32;
            let mut sum_sq = 0.0f32;
            let mut cross = 0.0f32;
            for ty in 0..th {
                let r_row = (oy + ty) * rw + ox;
                let t_row = ty * tw;
                for tx in 0..tw {
                    let rv = roi_gray[r_row + tx];
                    sum += rv;
                    sum_sq += rv * rv;
                    cross += rv * tpl_centered[t_row + tx];
                }
            }
            let mean = sum / n;
            let patch_var = (sum_sq - n * mean * mean).max(0.0);
            let denom = patch_var.sqrt() * tpl_norm;
            if denom < 1e-4 {
                0.0
            } else {
                // Map ZNCC [-1, 1] -> [0, 1] clamping negative correlations to 0.
                (cross / denom).clamp(0.0, 1.0)
            }
        }
    };

    let mut candidates: Vec<(usize, usize, f32)> = Vec::new();
    let coarse_thresh = (opts.threshold - 0.12).max(0.0);

    for oy in (0..=max_y).step_by(stride) {
        for ox in (0..=max_x).step_by(stride) {
            let s = score_at(ox, oy);
            if s >= if stride > 1 { coarse_thresh } else { opts.threshold } {
                candidates.push((ox, oy, s));
            }
        }
    }

    // Refine around coarse hits if stride > 1.
    if stride > 1 {
        let mut refined = Vec::new();
        for (cx, cy, _) in candidates {
            let x_lo = cx.saturating_sub(stride);
            let x_hi = (cx + stride).min(max_x);
            let y_lo = cy.saturating_sub(stride);
            let y_hi = (cy + stride).min(max_y);
            for oy in y_lo..=y_hi {
                for ox in x_lo..=x_hi {
                    let s = score_at(ox, oy);
                    if s >= opts.threshold {
                        refined.push((ox, oy, s));
                    }
                }
            }
        }
        candidates = refined;
    }

    // Sort highest score first and apply Non-Maximum Suppression.
    candidates.sort_by(|a, b| b.2.total_cmp(&a.2));

    let mut results: Vec<MatchResult> = Vec::new();
    for (ox, oy, score) in candidates {
        let rect = BoxRect::from_pixels(
            (rx + ox) as f32,
            (ry + oy) as f32,
            tw as f32,
            th as f32,
            frame.width,
            frame.height,
        );
        let suppressed = results
            .iter()
            .any(|existing| box_iou(&existing.rect, &rect) > opts.nms_iou);
        if !suppressed {
            results.push(MatchResult {
                name: feature.name.clone(),
                rect,
                score,
            });
            if results.len() >= opts.max_results {
                break;
            }
        }
    }

    results
}

#[inline]
fn rgb_to_luma(r: u8, g: u8, b: u8) -> f32 {
    0.299 * r as f32 + 0.587 * g as f32 + 0.114 * b as f32
}

fn box_iou(a: &BoxRect, b: &BoxRect) -> f32 {
    let x1 = a.x.max(b.x);
    let y1 = a.y.max(b.y);
    let x2 = (a.x + a.width).min(b.x + b.width);
    let y2 = (a.y + a.height).min(b.y + b.height);
    let inter = (x2 - x1).max(0.0) * (y2 - y1).max(0.0);
    let union = a.width * a.height + b.width * b.height - inter;
    if union <= 1e-6 {
        0.0
    } else {
        inter / union
    }
}

#[cfg(test)]
mod tests {
    use image::{Rgba, RgbaImage};
    use yep_device::Frame;

    use super::*;

    fn draw_patterned_patch(img: &mut RgbaImage, x0: u32, y0: u32, w: u32, h: u32) {
        for y in 0..h {
            for x in 0..w {
                let r = ((x * 13 + y * 7) % 255) as u8;
                let g = ((x * 5 + y * 19) % 255) as u8;
                let b = ((x * 23 + y * 3) % 255) as u8;
                img.put_pixel(x0 + x, y0 + y, Rgba([r, g, b, 255]));
            }
        }
    }

    #[test]
    fn finds_exact_and_scaled_template() {
        let mut base = RgbaImage::from_pixel(320, 180, Rgba([20, 20, 30, 255]));
        draw_patterned_patch(&mut base, 100, 60, 32, 24);
        let tpl = image::imageops::crop_imm(&base, 100, 60, 32, 24).to_image();

        let feature = TemplateFeature {
            name: "btn_play".into(),
            ref_width: 320,
            ref_height: 180,
            default_box: BoxRect::from_pixels(100.0, 60.0, 32.0, 24.0, 320, 180),
            image: tpl,
        };

        // 1. Same resolution match
        let frame_1x = Frame::new(320, 180, base.clone().into_raw());
        let hits = match_template(&frame_1x, &feature, &MatchOptions::default());
        assert_eq!(hits.len(), 1);
        assert!(hits[0].score > 0.99);
        let (px, py, _, _) = hits[0].rect.to_pixels(320, 180);
        assert!((px - 100.0).abs() <= 1.0);
        assert!((py - 60.0).abs() <= 1.0);

        // 2. 2x scaled frame (640x360) should still find the same normalized location!
        let scaled = image::imageops::resize(&base, 640, 360, FilterType::Triangle);
        let frame_2x = Frame::new(640, 360, scaled.into_raw());
        let hits_2x = match_template(&frame_2x, &feature, &MatchOptions::default());
        assert!(!hits_2x.is_empty());
        assert!(hits_2x[0].score > 0.90);
        assert!((hits_2x[0].rect.x - feature.default_box.x).abs() < 0.02);
        assert!((hits_2x[0].rect.y - feature.default_box.y).abs() < 0.02);
    }
}
