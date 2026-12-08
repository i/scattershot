use scattershot_detect::TextLine;

use super::OcrError;

pub fn recognize_text(_width: u32, _height: u32, _rgba: &[u8]) -> Result<Vec<TextLine>, OcrError> {
    Ok(Vec::new())
}
