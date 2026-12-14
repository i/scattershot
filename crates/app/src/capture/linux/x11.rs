//! Capturing an X11 screen: one root-window read for every monitor, plus the
//! windows the window manager shows on the current workspace.

use std::fmt::Display;

use scattershot_core::Point;
use x11rb::connection::Connection;
use x11rb::protocol::xproto::{
    ConnectionExt as _, ImageFormat, ImageOrder, Screen, Setup, VisualClass, Visualid,
};

use super::frames_on_display;
use crate::capture::{Capture, CaptureError, DisplayCapture};
use crate::screenshot::Screenshot;
use monitors::Monitor;
use pixels::{PixelFormat, Region};

mod monitors;
mod pixels;
mod windows;

/// X11 has no display scaling of its own: one image pixel is one point.
const SCALE: f32 = 1.0;

/// Freezes the X server `DISPLAY` names.
pub(super) fn grab() -> Result<Capture, CaptureError> {
    let (conn, screen_number) = x11rb::connect(None).map_err(failed("connecting to X11"))?;
    grab_from(&conn, screen_number)
}

fn grab_from(conn: &impl Connection, screen_number: usize) -> Result<Capture, CaptureError> {
    let screen = &conn.setup().roots[screen_number];
    let root = screen.root;
    let (root_width, root_height) = (screen.width_in_pixels, screen.height_in_pixels);

    // Everything is requested before any reply is read so the server sees
    // one consistent moment.
    let pointer = conn
        .query_pointer(root)
        .map_err(failed("querying the pointer"))?;
    let image = conn
        .get_image(
            ImageFormat::Z_PIXMAP,
            root,
            0,
            0,
            root_width,
            root_height,
            !0,
        )
        .map_err(failed("reading the screen"))?;
    let mut monitors = monitors::query(conn, root).map_err(failed("reading the monitor layout"))?;
    let windows = windows::query(conn, root).map_err(failed("listing windows"))?;

    let pointer = pointer.reply().map_err(failed("querying the pointer"))?;
    let image = image.reply().map_err(failed("reading the screen"))?;
    let format = pixel_format(conn.setup(), screen, image.depth, image.visual)
        .map_err(CaptureError::Failed)?;

    if monitors.is_empty() {
        monitors.push(Monitor {
            name: String::new(),
            x: 0,
            y: 0,
            width: u32::from(root_width),
            height: u32::from(root_height),
        });
    }
    monitors::pointer_first(
        &mut monitors,
        i32::from(pointer.root_x),
        i32::from(pointer.root_y),
    );

    let root_pixels = Region {
        x: 0,
        y: 0,
        width: u32::from(root_width),
        height: u32::from(root_height),
    };
    let mut displays = Vec::new();
    for monitor in &monitors {
        let Some(region) = clip_to_root(monitor, root_pixels) else {
            continue;
        };
        let rgba = format
            .to_rgba(&image.data, root_pixels.width, region)
            .map_err(CaptureError::Failed)?;
        let origin = Point::new(region.x as f32, region.y as f32);
        displays.push(DisplayCapture {
            origin,
            size: region.size(),
            scale: SCALE,
            image: Screenshot {
                name: String::new(),
                width: region.width,
                height: region.height,
                rgba,
            },
            windows: frames_on_display(&windows, origin, SCALE, region.size()),
            output: Some(monitor.name.clone()).filter(|name| !name.is_empty()),
        });
    }
    if displays.is_empty() {
        return Err(CaptureError::Failed(
            "no monitor lies inside the X screen".into(),
        ));
    }
    Ok(Capture { displays })
}

/// The part of the monitor the root window actually has pixels for.
fn clip_to_root(monitor: &Monitor, root: Region) -> Option<Region> {
    let left = monitor.x.max(0) as i64;
    let top = monitor.y.max(0) as i64;
    let right = (i64::from(monitor.x) + i64::from(monitor.width)).min(i64::from(root.width));
    let bottom = (i64::from(monitor.y) + i64::from(monitor.height)).min(i64::from(root.height));
    (right > left && bottom > top).then(|| Region {
        x: left as u32,
        y: top as u32,
        width: (right - left) as u32,
        height: (bottom - top) as u32,
    })
}

/// How the server lays out the pixels of an image with this depth and
/// visual.
fn pixel_format(
    setup: &Setup,
    screen: &Screen,
    depth: u8,
    visual_id: Visualid,
) -> Result<PixelFormat, String> {
    let storage = setup
        .pixmap_formats
        .iter()
        .find(|format| format.depth == depth)
        .ok_or_else(|| format!("the server has no pixmap format for depth {depth}"))?;
    let visual = screen
        .allowed_depths
        .iter()
        .flat_map(|allowed| &allowed.visuals)
        .find(|visual| visual.visual_id == visual_id)
        .ok_or("the screen's visual is unknown")?;
    if visual.class != VisualClass::TRUE_COLOR && visual.class != VisualClass::DIRECT_COLOR {
        return Err("the screen uses an indexed color visual, which isn't supported".into());
    }
    PixelFormat::new(
        storage.bits_per_pixel,
        storage.scanline_pad,
        setup.image_byte_order == ImageOrder::MSB_FIRST,
        [visual.red_mask, visual.green_mask, visual.blue_mask],
    )
}

fn failed<E: Display>(action: &'static str) -> impl Fn(E) -> CaptureError {
    move |error| CaptureError::Failed(format!("{action}: {error}"))
}

#[cfg(test)]
mod tests {
    use std::io::{BufRead, BufReader};
    use std::process::{Child, Command, Stdio};

    use scattershot_core::{Rect, Size};
    use x11rb::COPY_DEPTH_FROM_PARENT;
    use x11rb::protocol::xproto::{AtomEnum, CreateWindowAux, PropMode, WindowClass};
    use x11rb::wrapper::ConnectionExt as _;

    use super::*;

    fn monitor(x: i32, y: i32, width: u32, height: u32) -> Monitor {
        Monitor {
            name: "DP-1".into(),
            x,
            y,
            width,
            height,
        }
    }

    #[test]
    fn a_monitor_beyond_the_root_edge_is_clipped_to_the_pixels_that_exist() {
        let root = Region {
            x: 0,
            y: 0,
            width: 3000,
            height: 1080,
        };

        let region = clip_to_root(&monitor(1920, 0, 1920, 1080), root).unwrap();

        assert_eq!(
            region,
            Region {
                x: 1920,
                y: 0,
                width: 1080,
                height: 1080
            }
        );
        assert!(clip_to_root(&monitor(3000, 0, 100, 100), root).is_none());
    }

    /// A private X server that dies with the guard.
    struct Xvfb {
        process: Child,
        display: String,
    }

    impl Xvfb {
        /// `None` when Xvfb isn't installed, so machines without it skip the
        /// real-server tests.
        fn start(screen: &str) -> Option<Self> {
            let mut process = Command::new("Xvfb")
                .args([
                    "-displayfd",
                    "1",
                    "-nolisten",
                    "tcp",
                    "-br",
                    "-screen",
                    "0",
                    screen,
                ])
                .stdout(Stdio::piped())
                .stderr(Stdio::null())
                .spawn()
                .ok()?;
            let mut number = String::new();
            let stdout = process.stdout.take().expect("stdout is piped");
            BufReader::new(stdout).read_line(&mut number).ok()?;
            let display = format!(":{}", number.trim());
            Some(Self { process, display })
        }
    }

    impl Drop for Xvfb {
        fn drop(&mut self) {
            let _ = self.process.kill();
            let _ = self.process.wait();
        }
    }

    /// Paints a window of one `pixel` on a fresh Xvfb of `screen_spec` and
    /// checks it appears both in the image and in the window list.
    fn captures_a_painted_window(screen_spec: &str, pixel: u32, expected_rgb: [u8; 3]) {
        let Some(server) = Xvfb::start(screen_spec) else {
            eprintln!("skipped: Xvfb isn't available");
            return;
        };
        let (conn, screen_number) = x11rb::connect(Some(&server.display)).unwrap();
        let root = conn.setup().roots[screen_number].root;
        let window = conn.generate_id().unwrap();
        conn.create_window(
            COPY_DEPTH_FROM_PARENT,
            window,
            root,
            10,
            20,
            50,
            40,
            0,
            WindowClass::INPUT_OUTPUT,
            0,
            &CreateWindowAux::new().background_pixel(pixel),
        )
        .unwrap();
        conn.change_property8(
            PropMode::REPLACE,
            window,
            AtomEnum::WM_NAME,
            AtomEnum::STRING,
            b"probe",
        )
        .unwrap();
        conn.change_property8(
            PropMode::REPLACE,
            window,
            AtomEnum::WM_CLASS,
            AtomEnum::STRING,
            b"probe\0Probe\0",
        )
        .unwrap();
        conn.map_window(window).unwrap();
        // The round trip guarantees the server has mapped and painted it.
        conn.get_input_focus().unwrap().reply().unwrap();

        let capture = grab_from(&conn, screen_number).unwrap();

        assert_eq!(capture.displays.len(), 1);
        let display = &capture.displays[0];
        let rgba_at = |x: usize, y: usize| {
            let start = (y * display.image.width as usize + x) * 4;
            display.image.rgba[start..start + 4].to_vec()
        };
        let [red, green, blue] = expected_rgb;
        assert_eq!(rgba_at(15, 25), [red, green, blue, 255]);
        assert_eq!(rgba_at(5, 5), [0, 0, 0, 255]);
        assert_eq!(display.windows.len(), 1);
        assert_eq!(
            display.windows[0].rect,
            Rect::from_origin_size(Point::new(10.0, 20.0), Size::new(50.0, 40.0))
        );
        assert_eq!(display.windows[0].title, "probe");
        assert_eq!(display.windows[0].app, "Probe");
    }

    #[test]
    fn captures_a_24_bit_xvfb_screen() {
        captures_a_painted_window("200x100x24", 0x00ff_8040, [0xff, 0x80, 0x40]);
    }

    #[test]
    fn captures_a_16_bit_xvfb_screen() {
        captures_a_painted_window("200x100x16", 0xf800, [255, 0, 0]);
    }
}
