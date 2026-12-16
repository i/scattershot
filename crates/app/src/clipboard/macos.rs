use objc2::rc::Retained;
use objc2::runtime::ProtocolObject;
use objc2_app_kit::{NSPasteboard, NSPasteboardItem, NSPasteboardType, NSPasteboardTypePNG};
use objc2_foundation::{NSArray, NSData};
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
    // Some paste targets prefer plain text even when the image is listed first.
    if !item.setData_forType(&NSData::from_vec(png), png_type()) {
        return Err(ClipboardError("could not prepare the clipboard PNG".into()));
    }

    let items = NSArray::from_slice(&[ProtocolObject::from_ref(&*item)]);
    pasteboard.clearContents();
    if !pasteboard.writeObjects(&items) {
        return Err(ClipboardError("the pasteboard rejected the image".into()));
    }
    Ok(())
}

#[expect(
    unsafe_code,
    reason = "AppKit exposes the PNG pasteboard type as a foreign static"
)]
fn png_type() -> &'static NSPasteboardType {
    // SAFETY: AppKit defines this as an immutable, process-lifetime NSString.
    unsafe { NSPasteboardTypePNG }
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
    fn offers_only_the_png_to_paste_targets_and_embeds_the_prompt() {
        autoreleasepool(|_| {
            let pasteboard = PrivatePasteboard(NSPasteboard::pasteboardWithUniqueName());
            let document = Document::new(17, 11);
            let annotated = scattershot_render::composite(&document, &[255; 17 * 11 * 4]);
            let prompt = "Feedback on the attached screenshot.\n- Move ‘Save’ left.";
            write(&pasteboard.0, &annotated, prompt).unwrap();

            let items = pasteboard.0.pasteboardItems().unwrap();
            assert_eq!(items.count(), 1);
            let item = items.firstObject().unwrap();
            assert_eq!(item.types().count(), 1);
            let png = item.dataForType(png_type()).unwrap().to_vec();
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
        });
    }
}
