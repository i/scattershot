use objc2_core_foundation::{CGPoint, CGRect, CGSize};
use objc2_core_graphics::{
    CGBitmapContextCreate, CGBlendMode, CGColorSpace, CGContext, CGImage, CGImageAlphaInfo,
    CGImageByteOrderInfo, kCGColorSpaceSRGB,
};

use crate::screenshot::Screenshot;

use super::CaptureError;

#[expect(
    unsafe_code,
    reason = "a Core Graphics bitmap context writes into the screenshot buffer"
)]
pub(super) fn rgba(image: &CGImage) -> Result<Screenshot, CaptureError> {
    let width = CGImage::width(Some(image));
    let height = CGImage::height(Some(image));
    let stride = width * 4;
    let mut rgba = vec![0; stride * height];
    // SAFETY: This is a process-lifetime Core Graphics color space name.
    let srgb = CGColorSpace::with_name(Some(unsafe { kCGColorSpaceSRGB }))
        .ok_or_else(|| CaptureError::Failed("could not create the sRGB color space".into()))?;
    let format = CGImageByteOrderInfo::Order32Big.0 | CGImageAlphaInfo::NoneSkipLast.0;
    // SAFETY: The buffer has `height` rows of `stride` writable bytes and is not accessed
    // or moved while the context borrows it.
    let context = unsafe {
        CGBitmapContextCreate(
            rgba.as_mut_ptr().cast(),
            width,
            height,
            8,
            stride,
            Some(&srgb),
            format,
        )
    }
    .ok_or_else(|| CaptureError::Failed("could not allocate the screenshot bitmap".into()))?;
    CGContext::set_blend_mode(Some(&context), CGBlendMode::Copy);
    CGContext::draw_image(
        Some(&context),
        CGRect::new(CGPoint::ZERO, CGSize::new(width as f64, height as f64)),
        Some(image),
    );
    drop(context);

    // The skipped byte has no defined value in RGBX; Screenshot requires opaque RGBA.
    for [_, _, _, alpha] in rgba.as_chunks_mut::<4>().0 {
        *alpha = 255;
    }
    Ok(Screenshot {
        name: String::new(),
        width: width as u32,
        height: height as u32,
        rgba,
    })
}
