use scattershot_core::{Color, Rect};
use tiny_skia::{BlendMode, IntSize, Pixmap, PixmapPaint, PremultipliedColorU8, Transform};

#[derive(Clone, Copy)]
pub(crate) struct Screenshot<'a> {
    pub width: u32,
    pub height: u32,
    rgba: &'a [[u8; 4]],
}

impl<'a> Screenshot<'a> {
    pub fn new(width: u32, height: u32, rgba: &'a [u8]) -> Self {
        let (rgba, tail) = rgba.as_chunks::<4>();
        assert!(
            tail.is_empty() && rgba.len() == width as usize * height as usize,
            "the buffer holds width * height RGBA pixels"
        );
        Self {
            width,
            height,
            rgba,
        }
    }

    pub fn pixel(self, x: u32, y: u32) -> [u8; 4] {
        premultiply(self.rgba[y as usize * self.width as usize + x as usize])
    }

    pub fn pixmap(self) -> Pixmap {
        self.crop(0, 0, self.width, self.height)
    }

    pub fn crop(self, x: u32, y: u32, width: u32, height: u32) -> Pixmap {
        let size = IntSize::from_wh(width, height).expect("a crop has a positive size");
        let first = self.width as usize * y as usize;
        let last = first + self.width as usize * height as usize;
        let data = self.rgba[first..last]
            .chunks_exact(self.width as usize)
            .flat_map(|row| &row[x as usize..(x + width) as usize])
            .copied()
            .flat_map(premultiply)
            .collect();
        Pixmap::from_vec(data, size).expect("the buffer holds the cropped pixels")
    }
}

pub(crate) fn copy_pixels(destination: &mut Pixmap, source: &Pixmap, x: i32, y: i32) {
    destination.draw_pixmap(
        x,
        y,
        source.as_ref(),
        &PixmapPaint {
            blend_mode: BlendMode::Source,
            ..PixmapPaint::default()
        },
        Transform::identity(),
        None,
    );
}

pub(crate) fn size(rect: Rect) -> (u32, u32) {
    (rect.width() as u32, rect.height() as u32)
}

pub(crate) fn premultiplied_color(channels: [u8; 4]) -> PremultipliedColorU8 {
    let [red, green, blue, alpha] = channels;
    PremultipliedColorU8::from_rgba(red, green, blue, alpha).expect("channels are premultiplied")
}

pub(crate) fn straight_color(channels: [u8; 4]) -> Color {
    let color = premultiplied_color(channels).demultiply();
    Color::rgb(color.red(), color.green(), color.blue()).with_alpha(color.alpha())
}

pub(crate) fn premultiply([red, green, blue, alpha]: [u8; 4]) -> [u8; 4] {
    let scale = |channel: u8| ((u16::from(channel) * u16::from(alpha) + 127) / 255) as u8;
    [scale(red), scale(green), scale(blue), alpha]
}
