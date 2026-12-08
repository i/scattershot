use std::path::{Path, PathBuf};

/// The image being annotated. Never modified: annotations live beside it in a
/// `Document` and are drawn over a copy when exported.
pub struct Screenshot {
    /// Absolute, so a prompt that names it works from any directory.
    pub path: PathBuf,
    pub width: u32,
    pub height: u32,
    /// Straight RGBA, row-major.
    pub rgba: Vec<u8>,
}

impl Screenshot {
    pub fn load(path: &Path) -> Result<Self, image::ImageError> {
        let path = path.canonicalize()?;
        let image = image::open(&path)?.into_rgba8();
        Ok(Self {
            path,
            width: image.width(),
            height: image.height(),
            rgba: image.into_raw(),
        })
    }
}
