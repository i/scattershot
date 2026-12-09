use objc2_core_foundation::{
    CFArray, CFDictionary, CFNumber, CFRetained, CFString, CFType, CGRect,
};
use objc2_core_graphics::{
    CGRectMakeWithDictionaryRepresentation, CGWindowListCopyWindowInfo, CGWindowListOption,
    kCGNullWindowID, kCGWindowAlpha, kCGWindowBounds, kCGWindowLayer, kCGWindowName,
    kCGWindowOwnerName,
};
use scattershot_core::{Point, Rect, Size};

use super::{CaptureError, DesktopWindow};

type WindowInfo = CFDictionary<CFString, CFType>;

#[expect(
    unsafe_code,
    reason = "Core Graphics erases the window list's generic types"
)]
pub(super) fn snapshot() -> Result<Vec<DesktopWindow>, CaptureError> {
    let entries = CGWindowListCopyWindowInfo(
        CGWindowListOption::OptionOnScreenOnly | CGWindowListOption::ExcludeDesktopElements,
        kCGNullWindowID,
    )
    .ok_or_else(|| CaptureError::Failed("could not list on-screen windows".into()))?;
    // SAFETY: Core Graphics returns an immutable array of dictionaries with string keys
    // and Core Foundation values, in front-to-back order.
    let entries = unsafe { CFRetained::cast_unchecked::<CFArray<WindowInfo>>(entries) };
    Ok(entries
        .iter()
        .filter_map(|entry| parse_window(&entry))
        .collect())
}

#[expect(
    unsafe_code,
    reason = "Core Graphics declares window key constants as foreign statics"
)]
fn parse_window(entry: &WindowInfo) -> Option<DesktopWindow> {
    let mut bounds = CGRect::default();
    // SAFETY: The keys are Core Graphics string constants. Its bounds dictionary has the
    // representation CGRectMakeWithDictionaryRepresentation expects, and bounds is writable.
    let (layer, alpha, app, title) = unsafe {
        let dict = entry.get(kCGWindowBounds)?;
        if !CGRectMakeWithDictionaryRepresentation(
            Some(dict.downcast_ref::<CFDictionary>()?),
            &mut bounds,
        ) {
            return None;
        }
        let layer = entry
            .get(kCGWindowLayer)?
            .downcast_ref::<CFNumber>()?
            .as_i32()?;
        let alpha = entry
            .get(kCGWindowAlpha)?
            .downcast_ref::<CFNumber>()?
            .as_f64()?;
        (
            layer,
            alpha,
            window_string(entry, kCGWindowOwnerName),
            window_string(entry, kCGWindowName),
        )
    };
    Some(DesktopWindow {
        rect: Rect::from_origin_size(
            Point::new(bounds.origin.x as f32, bounds.origin.y as f32),
            Size::new(bounds.size.width as f32, bounds.size.height as f32),
        ),
        app,
        title,
        layer,
        alpha,
    })
}

fn window_string(entry: &WindowInfo, key: &CFString) -> String {
    entry
        .get(key)
        .and_then(|value| value.downcast_ref::<CFString>().map(ToString::to_string))
        .unwrap_or_default()
}
