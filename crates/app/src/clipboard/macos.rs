use objc2::rc::Retained;
use objc2::runtime::ProtocolObject;
use objc2_app_kit::{
    NSPasteboard, NSPasteboardItem, NSPasteboardType, NSPasteboardTypePNG, NSPasteboardTypeString,
};
use objc2_foundation::{NSArray, NSData, NSString};
use scattershot_render::Pixmap;

use super::ClipboardError;

use crate::export;

pub struct SystemClipboard(Retained<NSPasteboard>);

impl SystemClipboard {
    pub fn new() -> Result<Self, ClipboardError> {
        Ok(Self(NSPasteboard::generalPasteboard()))
    }

    pub fn copy(&mut self, annotated: &Pixmap, prompt: &str) -> Result<(), ClipboardError> {
        write(&self.0, annotated, prompt)
    }
}

fn write(
    pasteboard: &NSPasteboard,
    annotated: &Pixmap,
    prompt: &str,
) -> Result<(), ClipboardError> {
    let mut png = Vec::new();
    export::write_png(&mut png, annotated, prompt)
        .map_err(|error| ClipboardError(format!("could not encode the annotated PNG: {error}")))?;
    let item = NSPasteboardItem::new();
    let (png_type, string_type) = pasteboard_types();
    if !item.setData_forType(&NSData::from_vec(png), png_type) {
        return Err(ClipboardError("could not prepare the clipboard PNG".into()));
    }
    if !item.setString_forType(&NSString::from_str(prompt), string_type) {
        return Err(ClipboardError(
            "could not prepare the clipboard prompt".into(),
        ));
    }

    let items = NSArray::from_slice(&[ProtocolObject::from_ref(&*item)]);
    pasteboard.clearContents();
    if !pasteboard.writeObjects(&items) {
        return Err(ClipboardError(
            "the pasteboard rejected the image and prompt".into(),
        ));
    }
    Ok(())
}

#[expect(
    unsafe_code,
    reason = "AppKit exposes pasteboard types as foreign statics"
)]
fn pasteboard_types() -> (&'static NSPasteboardType, &'static NSPasteboardType) {
    // SAFETY: AppKit defines both types as immutable, process-lifetime NSString objects.
    unsafe { (NSPasteboardTypePNG, NSPasteboardTypeString) }
}

#[cfg(test)]
mod tests {
    use objc2::rc::autoreleasepool;
    use scattershot_core::Document;

    use super::*;

    struct PrivatePasteboard(Retained<NSPasteboard>);

    impl Drop for PrivatePasteboard {
        #[expect(
            unsafe_code,
            reason = "objc2 does not bind NSPasteboard.releaseGlobally"
        )]
        fn drop(&mut self) {
            // SAFETY: This board was created with a unique name for this test and will not be used again.
            unsafe {
                let _: () = objc2::msg_send![&*self.0, releaseGlobally];
            }
        }
    }

    #[test]
    fn writes_one_item_with_the_prompt_in_png_metadata_and_as_text() {
        autoreleasepool(|_| {
            let pasteboard = PrivatePasteboard(NSPasteboard::pasteboardWithUniqueName());
            let document = Document::new(17, 11);
            let annotated = scattershot_render::composite(&document, &[255; 17 * 11 * 4]);
            let prompt = "Feedback on the attached screenshot.\n- Move ‘Save’ left.";
            write(&pasteboard.0, &annotated, prompt).unwrap();

            let items = pasteboard.0.pasteboardItems().unwrap();
            assert_eq!(items.count(), 1);
            let item = items.firstObject().unwrap();
            let (png_type, string_type) = pasteboard_types();
            let png = item.dataForType(png_type).unwrap().to_vec();
            let decoded = Pixmap::decode_png(&png).unwrap();
            assert_eq!(decoded.width(), annotated.width());
            assert_eq!(decoded.height(), annotated.height());
            let reader = png::Decoder::new(std::io::Cursor::new(&png))
                .read_info()
                .unwrap();
            let description = reader
                .info()
                .utf8_text
                .iter()
                .find(|chunk| chunk.keyword == "Description")
                .expect("clipboard PNG contains the prompt");
            assert_eq!(description.get_text().unwrap(), prompt);
            assert_eq!(item.stringForType(string_type).unwrap().to_string(), prompt);
        });
    }
}
