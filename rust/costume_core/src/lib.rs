#![forbid(unsafe_code)]

use thiserror::Error;

pub mod atlas;
pub mod inspect;
pub mod pipeline;
pub mod project;
pub mod psd;
pub mod session;

#[derive(Debug, Error)]
pub enum CoreError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("Import/Export error: {0}")]
    Import(#[from] ayatsuri_import::ImportError),
    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("Image error: {0}")]
    Image(#[from] image::ImageError),
    #[error("ZIP error: {0}")]
    Zip(#[from] zip::result::ZipError),
    #[error("Empty alpha mask for costume item '{0}'")]
    EmptyAlpha(String),
    #[error("Atlas overflow: {0}")]
    AtlasOverflow(String),
    #[error("Invalid project or model state: {0}")]
    InvalidState(String),
}
