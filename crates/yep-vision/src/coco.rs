use std::collections::HashMap;
use std::path::Path;

use image::RgbaImage;
use serde::{Deserialize, Serialize};
use yep_device::BoxRect;

use crate::{Result, VisionError};

/// Standard COCO annotation dataset schema (compatible with ok-script COCO assets).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CocoDataset {
    #[serde(default)]
    pub images: Vec<CocoImage>,
    #[serde(default)]
    pub annotations: Vec<CocoAnnotation>,
    #[serde(default)]
    pub categories: Vec<CocoCategory>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CocoImage {
    pub id: u64,
    pub file_name: String,
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CocoAnnotation {
    pub id: u64,
    pub image_id: u64,
    pub category_id: u64,
    /// `[x, y, width, height]` in reference image pixel coordinates.
    pub bbox: [f32; 4],
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CocoCategory {
    pub id: u64,
    pub name: String,
}

/// A cropped, resolution-aware template feature loaded from COCO or raw images.
#[derive(Debug, Clone)]
pub struct TemplateFeature {
    pub name: String,
    /// Reference resolution of the source screenshot this template was cropped from.
    pub ref_width: u32,
    pub ref_height: u32,
    /// Default normalized bounding box where this feature appeared in the reference screenshot.
    pub default_box: BoxRect,
    /// Cropped RGBA8 template image at reference resolution.
    pub image: RgbaImage,
}

/// Collection of named template features for a Game Pack.
#[derive(Debug, Default, Clone)]
pub struct FeatureSet {
    features: HashMap<String, TemplateFeature>,
}

impl FeatureSet {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn insert(&mut self, feature: TemplateFeature) {
        self.features.insert(feature.name.clone(), feature);
    }

    pub fn get(&self, name: &str) -> Option<&TemplateFeature> {
        self.features.get(name)
    }

    pub fn names(&self) -> Vec<String> {
        let mut names: Vec<String> = self.features.keys().cloned().collect();
        names.sort();
        names
    }

    pub fn len(&self) -> usize {
        self.features.len()
    }

    pub fn is_empty(&self) -> bool {
        self.features.is_empty()
    }

    /// Load a Game Pack's `assets/coco.json` if present; returns an empty set if missing.
    pub fn load_from_pack_dir(pack_root: &Path) -> Result<Self> {
        let assets_dir = pack_root.join("assets");
        let coco_path = assets_dir.join("coco.json");
        if !coco_path.is_file() {
            return Ok(Self::new());
        }
        Self::load_coco(&coco_path, &assets_dir)
    }

    pub fn load_coco(coco_path: &Path, assets_dir: &Path) -> Result<Self> {
        let raw = std::fs::read_to_string(coco_path)?;
        let dataset: CocoDataset = serde_json::from_str(&raw)?;

        let images_by_id: HashMap<u64, &CocoImage> =
            dataset.images.iter().map(|i| (i.id, i)).collect();
        let categories_by_id: HashMap<u64, &CocoCategory> =
            dataset.categories.iter().map(|c| (c.id, c)).collect();

        // Cache loaded source images so multiple annotations from one screenshot decode once.
        let mut loaded_images: HashMap<u64, RgbaImage> = HashMap::new();
        let mut set = FeatureSet::new();

        for ann in &dataset.annotations {
            let img_meta = images_by_id.get(&ann.image_id).ok_or_else(|| {
                VisionError::InvalidCoco(format!(
                    "annotation {} references unknown image_id {}",
                    ann.id, ann.image_id
                ))
            })?;
            let cat = categories_by_id.get(&ann.category_id).ok_or_else(|| {
                VisionError::InvalidCoco(format!(
                    "annotation {} references unknown category_id {}",
                    ann.id, ann.category_id
                ))
            })?;

            if !loaded_images.contains_key(&img_meta.id) {
                let candidate_a = assets_dir.join(&img_meta.file_name);
                let candidate_b = assets_dir.join("images").join(&img_meta.file_name);
                let img_path = if candidate_a.is_file() {
                    candidate_a
                } else {
                    candidate_b
                };
                let rgba = image::open(&img_path)
                    .map_err(|e| {
                        VisionError::Image(format!("failed to open {}: {e}", img_path.display()))
                    })?
                    .to_rgba8();
                loaded_images.insert(img_meta.id, rgba);
            }

            let src = &loaded_images[&img_meta.id];
            let [bx, by, bw, bh] = ann.bbox;
            let x = (bx.max(0.0) as u32).min(src.width().saturating_sub(1));
            let y = (by.max(0.0) as u32).min(src.height().saturating_sub(1));
            let w = (bw.max(1.0) as u32).min(src.width().saturating_sub(x));
            let h = (bh.max(1.0) as u32).min(src.height().saturating_sub(y));

            let cropped = image::imageops::crop_imm(src, x, y, w, h).to_image();
            let ref_w = img_meta.width.max(src.width());
            let ref_h = img_meta.height.max(src.height());

            set.insert(TemplateFeature {
                name: cat.name.clone(),
                ref_width: ref_w,
                ref_height: ref_h,
                default_box: BoxRect::from_pixels(
                    x as f32, y as f32, w as f32, h as f32, ref_w, ref_h,
                ),
                image: cropped,
            });
        }

        Ok(set)
    }
}
