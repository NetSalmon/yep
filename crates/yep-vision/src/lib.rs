pub mod coco;
pub mod color;
pub mod error;
pub mod matcher;
pub mod ocr;

pub use coco::{FeatureSet, TemplateFeature};
pub use color::{color_ratio, find_color_bounds, sample_grid, ColorProbe, ColorRange};
pub use error::{Result, VisionError};
pub use matcher::{match_template, MatchOptions, MatchResult};
pub use ocr::{MockOcrEngine, NoopOcrEngine, OcrBox, OcrEngine};
