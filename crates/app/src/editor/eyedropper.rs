use std::sync::mpsc::{self, Receiver, TryRecvError};

use block2::RcBlock;
use egui::Context;
use objc2::MainThreadMarker;
use objc2_app_kit::{NSColor, NSColorSampler, NSColorSpace};
use scattershot_core::Color;

use super::Editor;

impl Editor {
    pub(super) fn sample_color(&mut self, ctx: &Context) {
        if self.color_sample.is_none() {
            self.color_sample = Some(start(ctx));
        }
    }
}

#[expect(
    unsafe_code,
    reason = "AppKit supplies the sampled color through a block"
)]
fn start(ctx: &Context) -> Receiver<Option<Color>> {
    let _main_thread = MainThreadMarker::new().expect("the eyedropper runs on the main thread");
    let viewport = ctx.viewport_id();
    let ctx = ctx.clone();
    let (sender, receiver) = mpsc::channel();
    let completion = RcBlock::new(move |color: *mut NSColor| {
        // SAFETY: The color is borrowed for this callback, or null on cancel.
        let color = unsafe { color.as_ref() }.and_then(srgb);
        if sender.send(color).is_ok() {
            ctx.request_repaint_of(viewport);
        }
    });
    // SAFETY: AppKit copies the block and retains the sampler until completion.
    unsafe { NSColorSampler::new().showSamplerWithSelectionHandler(&completion) };
    receiver
}

pub(super) fn poll(pending: &mut Option<Receiver<Option<Color>>>) -> Option<Color> {
    let result = pending.as_ref()?.try_recv();
    if result == Err(TryRecvError::Empty) {
        return None;
    }
    *pending = None;
    result.ok().flatten()
}

fn srgb(color: &NSColor) -> Option<Color> {
    let rgb = color.colorUsingColorSpace(&NSColorSpace::sRGBColorSpace())?;
    let channel = |value: f64| (value.clamp(0.0, 1.0) * 255.0).round() as u8;
    Some(Color::rgb(
        channel(rgb.redComponent()),
        channel(rgb.greenComponent()),
        channel(rgb.blueComponent()),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sampled_srgb_rounds_to_eight_bit_ink_without_alpha() {
        let color = NSColor::colorWithSRGBRed_green_blue_alpha(0.0, 0.5, 1.0, 0.25);
        assert_eq!(srgb(&color), Some(Color::rgb(0, 128, 255)));
    }
}
