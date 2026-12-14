//! Where each monitor sits inside the X root window.

use x11rb::connection::Connection;
use x11rb::errors::ReplyError;
use x11rb::protocol::randr::{self, ConnectionExt as _};
use x11rb::protocol::xproto::Window;

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Monitor {
    /// The RandR output name, e.g. "DP-1": what winit reports for the monitor.
    pub name: String,
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

impl Monitor {
    fn contains(&self, x: i32, y: i32) -> bool {
        x >= self.x
            && y >= self.y
            && i64::from(x) < i64::from(self.x) + i64::from(self.width)
            && i64::from(y) < i64::from(self.y) + i64::from(self.height)
    }
}

/// Every active monitor. Empty when the server has no RandR or no enabled
/// output, as on a bare Xvfb: the caller then treats the root as one screen.
pub(super) fn query(conn: &impl Connection, root: Window) -> Result<Vec<Monitor>, ReplyError> {
    if conn
        .extension_information(randr::X11_EXTENSION_NAME)?
        .is_none()
    {
        return Ok(Vec::new());
    }
    let resources = conn.randr_get_screen_resources_current(root)?.reply()?;
    let timestamp = resources.config_timestamp;
    let crtc_cookies = resources
        .crtcs
        .iter()
        .map(|&crtc| conn.randr_get_crtc_info(crtc, timestamp))
        .collect::<Result<Vec<_>, _>>()?;

    let mut monitors: Vec<Monitor> = Vec::new();
    for cookie in crtc_cookies {
        let crtc = cookie.reply()?;
        // A CRTC drives its outputs together; the first names the monitor.
        let Some(&output) = crtc.outputs.first() else {
            continue;
        };
        if crtc.width == 0 || crtc.height == 0 {
            continue;
        }
        let monitor = Monitor {
            name: String::new(),
            x: i32::from(crtc.x),
            y: i32::from(crtc.y),
            width: u32::from(crtc.width),
            height: u32::from(crtc.height),
        };
        if monitors.iter().any(|known| same_area(known, &monitor)) {
            continue;
        }
        let info = conn.randr_get_output_info(output, timestamp)?.reply()?;
        monitors.push(Monitor {
            name: String::from_utf8_lossy(&info.name).into_owned(),
            ..monitor
        });
    }
    Ok(monitors)
}

fn same_area(a: &Monitor, b: &Monitor) -> bool {
    (a.x, a.y, a.width, a.height) == (b.x, b.y, b.width, b.height)
}

/// Moves the monitor under the pointer to the front, keeping the rest in
/// their given order. The first display becomes the overlay's root viewport.
pub(super) fn pointer_first(monitors: &mut [Monitor], pointer_x: i32, pointer_y: i32) {
    monitors.sort_by_key(|monitor| !monitor.contains(pointer_x, pointer_y));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn monitor(name: &str, x: i32, y: i32) -> Monitor {
        Monitor {
            name: name.into(),
            x,
            y,
            width: 1920,
            height: 1080,
        }
    }

    #[test]
    fn the_monitor_under_the_pointer_goes_first_and_the_rest_keep_order() {
        let mut monitors = [
            monitor("left", 0, 0),
            monitor("middle", 1920, 0),
            monitor("right", 3840, 0),
        ];

        pointer_first(&mut monitors, 4000, 10);

        let names: Vec<_> = monitors
            .iter()
            .map(|monitor| monitor.name.as_str())
            .collect();
        assert_eq!(names, ["right", "left", "middle"]);
    }

    #[test]
    fn monitor_edges_belong_to_the_next_monitor() {
        let mut monitors = [monitor("left", 0, 0), monitor("right", 1920, 0)];

        pointer_first(&mut monitors, 1920, 0);

        assert_eq!(monitors[0].name, "right");
    }

    #[test]
    fn a_pointer_outside_every_monitor_changes_nothing() {
        let mut monitors = [monitor("a", 0, 0), monitor("b", 1920, 0)];

        pointer_first(&mut monitors, -5, -5);

        assert_eq!(monitors[0].name, "a");
    }
}
