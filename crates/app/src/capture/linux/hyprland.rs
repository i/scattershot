//! Capture on Hyprland: `hyprctl -j` describes monitors, windows and the
//! pointer, and `grim` grabs each output at its native pixel size.

use std::process::Command;
use std::thread;

use scattershot_core::{Point, Rect, Size};
use serde::Deserialize;

use crate::screenshot::Screenshot;

use super::super::{Capture, CaptureError, DisplayCapture, WindowFrame};
use super::{frames_on_display, run};

pub(super) fn grab() -> Result<Capture, CaptureError> {
    let monitors: Vec<Monitor> = hyprctl_json("monitors")?;
    // Older Hyprland releases have no `cursorpos`; the focused monitor then
    // stands in for the one under the pointer.
    let cursor: Option<Cursor> = hyprctl_json("cursorpos").ok();
    let clients: Vec<Client> = hyprctl_json("clients")?;

    let monitors = pointer_first(active_monitors(monitors), cursor)?;
    let windows = visible_windows(clients, &monitors);
    let displays = thread::scope(|scope| {
        let captures: Vec<_> = monitors
            .iter()
            .map(|monitor| scope.spawn(|| capture_monitor(monitor)))
            .collect();
        captures
            .into_iter()
            .zip(&monitors)
            .map(|(capture, monitor)| {
                let image = capture.join().map_err(|_| {
                    CaptureError::Failed(format!("the capture of {} panicked", monitor.name))
                })??;
                Ok(display_capture(monitor, image, &windows))
            })
            .collect::<Result<Vec<_>, CaptureError>>()
    })?;
    Ok(Capture { displays })
}

fn display_capture(
    monitor: &Monitor,
    image: Screenshot,
    windows: &[WindowFrame],
) -> DisplayCapture {
    let (logical_width, _) = monitor.logical_size();
    let scale = image.width as f32 / logical_width as f32;
    let origin = Point::new(monitor.x as f32, monitor.y as f32);
    let pixels = Size::new(image.width as f32, image.height as f32);
    DisplayCapture {
        origin,
        size: monitor.logical_size_points(),
        scale,
        windows: frames_on_display(windows, origin, scale, pixels),
        image,
        output: Some(monitor.name.clone()),
    }
}

fn capture_monitor(monitor: &Monitor) -> Result<Screenshot, CaptureError> {
    let scale = monitor.grim_scale().to_string();
    let png = run(
        Command::new("grim").args(["-o", &monitor.name, "-s", &scale, "-"]),
        "grim",
        "install grim, which captures Wayland outputs",
    )?;
    let image = image::load_from_memory_with_format(&png, image::ImageFormat::Png)
        .map_err(|error| {
            CaptureError::Failed(format!(
                "grim returned an unreadable image for {}: {error}",
                monitor.name
            ))
        })?
        .into_rgba8();
    Ok(Screenshot {
        name: String::new(),
        width: image.width(),
        height: image.height(),
        rgba: image.into_raw(),
    })
}

fn hyprctl_json<T: for<'de> Deserialize<'de>>(query: &str) -> Result<T, CaptureError> {
    let output = run(
        Command::new("hyprctl").args(["-j", query]),
        "hyprctl",
        "it ships with Hyprland and must be on PATH",
    )?;
    serde_json::from_slice(&output).map_err(|error| {
        CaptureError::Failed(format!("could not read `hyprctl -j {query}`: {error}"))
    })
}

#[derive(Deserialize)]
struct Cursor {
    x: f64,
    y: f64,
}

#[derive(Clone, Copy, Deserialize)]
struct WorkspaceRef {
    id: i64,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Monitor {
    id: i64,
    name: String,
    /// The mode's size in pixels, before the output transform.
    width: u32,
    height: u32,
    /// Layout position in logical points.
    x: f64,
    y: f64,
    scale: f64,
    transform: u8,
    active_workspace: WorkspaceRef,
    /// Id 0 while no special workspace is shown on this monitor.
    special_workspace: WorkspaceRef,
    #[serde(default)]
    focused: bool,
    #[serde(default)]
    disabled: bool,
    #[serde(default = "powered_on")]
    dpms_status: bool,
}

fn powered_on() -> bool {
    true
}

impl Monitor {
    /// Pixels as displayed: 90 and 270 degree transforms swap the mode's axes.
    fn pixel_size(&self) -> (u32, u32) {
        if self.transform % 2 == 1 {
            (self.height, self.width)
        } else {
            (self.width, self.height)
        }
    }

    /// The whole-point size the compositor advertises for the output.
    fn logical_size(&self) -> (u32, u32) {
        let (width, height) = self.pixel_size();
        (
            (f64::from(width) / self.scale).round() as u32,
            (f64::from(height) / self.scale).round() as u32,
        )
    }

    fn logical_size_points(&self) -> Size {
        let (width, height) = self.logical_size();
        Size::new(width as f32, height as f32)
    }

    /// The `grim -s` factor that yields exactly the displayed pixels. The
    /// advertised fractional scale is rounded in the JSON, so scaling the
    /// whole-point size by it could land a pixel or two off the native size.
    fn grim_scale(&self) -> f64 {
        let (pixels, _) = self.pixel_size();
        let (logical, _) = self.logical_size();
        f64::from(pixels) / f64::from(logical)
    }

    fn contains(&self, cursor: &Cursor) -> bool {
        let (width, height) = self.logical_size();
        cursor.x >= self.x
            && cursor.y >= self.y
            && cursor.x < self.x + f64::from(width)
            && cursor.y < self.y + f64::from(height)
    }
}

fn active_monitors(monitors: Vec<Monitor>) -> Vec<Monitor> {
    monitors
        .into_iter()
        .filter(|monitor| !monitor.disabled && monitor.dpms_status)
        .collect()
}

/// Orders monitors with the one under the pointer first, then by id. Without
/// a pointer position, or with it outside every monitor, the focused monitor
/// leads.
fn pointer_first(
    mut monitors: Vec<Monitor>,
    cursor: Option<Cursor>,
) -> Result<Vec<Monitor>, CaptureError> {
    if monitors.is_empty() {
        return Err(CaptureError::Failed(
            "hyprctl reports no active monitors".into(),
        ));
    }
    let leading = cursor
        .and_then(|cursor| {
            monitors
                .iter()
                .position(|monitor| monitor.contains(&cursor))
        })
        .or_else(|| monitors.iter().position(|monitor| monitor.focused))
        .unwrap_or(0);
    let leading_id = monitors[leading].id;
    monitors.sort_by_key(|monitor| (monitor.id != leading_id, monitor.id));
    Ok(monitors)
}

/// `fullscreen` is a bool on older Hyprland releases and a mode number on
/// newer ones.
#[derive(Clone, Copy, Default, Deserialize)]
#[serde(untagged)]
enum Fullscreen {
    #[default]
    Off,
    Flag(bool),
    Mode(i64),
}

impl Fullscreen {
    fn is_on(self) -> bool {
        match self {
            Self::Off => false,
            Self::Flag(on) => on,
            Self::Mode(mode) => mode > 0,
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Client {
    mapped: bool,
    hidden: bool,
    /// Layout position in logical points.
    at: [f64; 2],
    size: [f64; 2],
    workspace: WorkspaceRef,
    monitor: i64,
    class: String,
    #[serde(default)]
    initial_class: String,
    title: String,
    #[serde(default)]
    floating: bool,
    #[serde(default)]
    pinned: bool,
    #[serde(default)]
    fullscreen: Fullscreen,
    /// 0 for the most recently focused window; negative if never focused.
    #[serde(default, rename = "focusHistoryID")]
    focus_history_id: i64,
}

/// What a window is stacked with. Hyprland keeps no queryable z-order, so this
/// follows how it draws: special workspaces over regular ones, then
/// fullscreen, pinned, floating and tiled windows.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Layer {
    SpecialFullscreen,
    SpecialPinned,
    SpecialFloating,
    SpecialTiled,
    Fullscreen,
    Pinned,
    Floating,
    Tiled,
}

impl Client {
    fn layer(&self, on_special_workspace: bool) -> Layer {
        let kind = if self.fullscreen.is_on() {
            0
        } else if self.pinned {
            1
        } else if self.floating {
            2
        } else {
            3
        };
        match (on_special_workspace, kind) {
            (true, 0) => Layer::SpecialFullscreen,
            (true, 1) => Layer::SpecialPinned,
            (true, 2) => Layer::SpecialFloating,
            (true, _) => Layer::SpecialTiled,
            (false, 0) => Layer::Fullscreen,
            (false, 1) => Layer::Pinned,
            (false, 2) => Layer::Floating,
            (false, _) => Layer::Tiled,
        }
    }

    fn frame(&self) -> Option<WindowFrame> {
        let [width, height] = self.size;
        if width <= 0.0 || height <= 0.0 {
            return None;
        }
        let origin = Point::new(self.at[0] as f32, self.at[1] as f32);
        let app = if self.class.is_empty() {
            &self.initial_class
        } else {
            &self.class
        };
        Some(WindowFrame {
            rect: Rect::from_origin_size(origin, Size::new(width as f32, height as f32)),
            app: app.clone(),
            title: self.title.clone(),
        })
    }
}

/// Windows currently on screen, front to back, in desktop points. A window
/// counts when it is mapped, not hidden, and on the workspace its monitor is
/// showing (or on the monitor's open special workspace). A fullscreen window
/// covers the rest of its workspace. Within a layer, the most recently focused
/// window is frontmost; Hyprland raises floating windows on focus.
fn visible_windows(clients: Vec<Client>, monitors: &[Monitor]) -> Vec<WindowFrame> {
    let mut shown: Vec<(Layer, i64, i64, &Client)> = clients
        .iter()
        .filter(|client| client.mapped && !client.hidden)
        .filter_map(|client| {
            let monitor = monitors
                .iter()
                .find(|monitor| monitor.id == client.monitor)?;
            let workspace = client.workspace.id;
            let on_special =
                monitor.special_workspace.id != 0 && workspace == monitor.special_workspace.id;
            if !on_special && workspace != monitor.active_workspace.id {
                return None;
            }
            Some((
                client.layer(on_special),
                workspace,
                client.focus_history_id,
                client,
            ))
        })
        .collect();

    let fullscreen_workspaces: Vec<i64> = shown
        .iter()
        .filter(|(layer, ..)| matches!(layer, Layer::Fullscreen | Layer::SpecialFullscreen))
        .map(|(_, workspace, ..)| *workspace)
        .collect();
    shown.retain(|(layer, workspace, ..)| {
        matches!(layer, Layer::Fullscreen | Layer::SpecialFullscreen)
            || !fullscreen_workspaces.contains(workspace)
    });

    // Never-focused windows (negative history) sit behind focused ones.
    shown.sort_by_key(|(layer, _, history, _)| (*layer, *history < 0, *history));
    shown
        .into_iter()
        .filter_map(|(.., client)| client.frame())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const MONITORS: &str = r#"[
        {"id": 0, "name": "DP-1", "description": "Dell", "make": "Dell", "model": "U2720Q",
         "serial": "x", "width": 3840, "height": 2160, "refreshRate": 59.99700,
         "x": 0, "y": 0, "activeWorkspace": {"id": 1, "name": "1"},
         "specialWorkspace": {"id": 0, "name": ""}, "reserved": [0, 30, 0, 0],
         "scale": 1.50, "transform": 0, "focused": true, "dpmsStatus": true,
         "vrr": false, "disabled": false},
        {"id": 1, "name": "HDMI-A-1", "width": 1920, "height": 1080, "x": 2560, "y": -200,
         "activeWorkspace": {"id": 3, "name": "3"},
         "specialWorkspace": {"id": -98, "name": "special:scratch"},
         "scale": 1.00, "transform": 1, "focused": false, "dpmsStatus": true,
         "disabled": false},
        {"id": 2, "name": "eDP-1", "width": 1920, "height": 1200, "x": 0, "y": 1440,
         "activeWorkspace": {"id": 5, "name": "5"},
         "specialWorkspace": {"id": 0, "name": ""},
         "scale": 1.33, "transform": 0, "focused": false, "dpmsStatus": false,
         "disabled": false}
    ]"#;

    fn monitors() -> Vec<Monitor> {
        serde_json::from_str(MONITORS).unwrap()
    }

    fn window(address: &str, workspace: i64, monitor: i64, overrides: &str) -> Client {
        let mut json: serde_json::Value = serde_json::from_str(&format!(
            r#"{{"address": "0x{address}", "mapped": true, "hidden": false,
                "at": [10, 20], "size": [300, 200],
                "workspace": {{"id": {workspace}, "name": "{workspace}"}},
                "floating": false, "pinned": false, "monitor": {monitor},
                "class": "{address}", "title": "t-{address}", "initialClass": "{address}",
                "fullscreen": 0, "fullscreenClient": 0, "focusHistoryID": 5}}"#
        ))
        .unwrap();
        let overrides: serde_json::Value = serde_json::from_str(overrides).unwrap();
        json.as_object_mut()
            .unwrap()
            .extend(overrides.as_object().unwrap().clone());
        serde_json::from_value(json).unwrap()
    }

    fn apps(frames: &[WindowFrame]) -> Vec<&str> {
        frames.iter().map(|frame| frame.app.as_str()).collect()
    }

    #[test]
    fn sleeping_monitors_are_not_captured() {
        let names: Vec<_> = active_monitors(monitors())
            .into_iter()
            .map(|monitor| monitor.name)
            .collect();

        assert_eq!(names, ["DP-1", "HDMI-A-1"]);
    }

    #[test]
    fn rotated_monitor_swaps_pixel_axes_and_keeps_native_scale() {
        let monitors = monitors();
        let rotated = &monitors[1];

        assert_eq!(rotated.pixel_size(), (1080, 1920));
        assert_eq!(rotated.logical_size(), (1080, 1920));
        assert_eq!(rotated.grim_scale(), 1.0);
    }

    #[test]
    fn fractional_scale_asks_grim_for_exactly_the_native_width() {
        let monitors = monitors();
        let scaled = &monitors[0];
        let (logical_width, _) = scaled.logical_size();

        assert_eq!(logical_width, 2560);
        assert_eq!(scaled.grim_scale(), 1.5);

        let awkward = &monitors[2];
        let (logical_width, _) = awkward.logical_size();
        let grim_width = (f64::from(logical_width) * awkward.grim_scale()).round();
        assert_eq!(grim_width, 1920.0);
    }

    #[test]
    fn display_under_the_pointer_comes_first_not_the_focused_one() {
        let ordered = pointer_first(
            active_monitors(monitors()),
            Some(Cursor {
                x: 2700.0,
                y: 100.0,
            }),
        )
        .unwrap();

        let names: Vec<_> = ordered
            .iter()
            .map(|monitor| monitor.name.as_str())
            .collect();
        assert_eq!(names, ["HDMI-A-1", "DP-1"]);
    }

    #[test]
    fn monitor_edges_belong_to_the_next_monitor() {
        let ordered = pointer_first(
            active_monitors(monitors()),
            Some(Cursor { x: 2560.0, y: 0.0 }),
        )
        .unwrap();

        assert_eq!(ordered[0].name, "HDMI-A-1");
    }

    #[test]
    fn pointer_outside_every_monitor_falls_back_to_focused() {
        let ordered = pointer_first(
            active_monitors(monitors()),
            Some(Cursor {
                x: 5000.0,
                y: 5000.0,
            }),
        )
        .unwrap();

        assert_eq!(ordered[0].name, "DP-1");
    }

    #[test]
    fn no_monitors_is_an_error() {
        assert!(pointer_first(Vec::new(), None).is_err());
    }

    #[test]
    fn windows_on_inactive_workspaces_or_unmapped_are_dropped() {
        let monitors = active_monitors(monitors());
        let clients = vec![
            window("shown", 1, 0, "{}"),
            window("other-workspace", 2, 0, "{}"),
            window("unmapped", 1, 0, r#"{"mapped": false}"#),
            window("hidden", 1, 0, r#"{"hidden": true}"#),
            window("asleep-monitor", 5, 2, "{}"),
        ];

        assert_eq!(apps(&visible_windows(clients, &monitors)), ["shown"]);
    }

    #[test]
    fn special_workspace_shows_above_the_regular_one_only_while_open() {
        let monitors = active_monitors(monitors());
        let clients = vec![
            window("tiled", 3, 1, "{}"),
            window("scratch", -98, 1, r#"{"floating": true}"#),
            window("closed-scratch", -99, 1, "{}"),
        ];

        assert_eq!(
            apps(&visible_windows(clients, &monitors)),
            ["scratch", "tiled"]
        );
    }

    #[test]
    fn stacking_runs_fullscreen_pinned_floating_then_tiled_by_recent_focus() {
        let monitors = active_monitors(monitors());
        let clients = vec![
            window("tiled", 1, 0, r#"{"focusHistoryID": 0}"#),
            window(
                "float-old",
                1,
                0,
                r#"{"floating": true, "focusHistoryID": 3}"#,
            ),
            window(
                "float-new",
                1,
                0,
                r#"{"floating": true, "focusHistoryID": 1}"#,
            ),
            window(
                "pin",
                1,
                0,
                r#"{"floating": true, "pinned": true, "focusHistoryID": 4}"#,
            ),
            window("never", 1, 0, r#"{"floating": true, "focusHistoryID": -1}"#),
        ];

        assert_eq!(
            apps(&visible_windows(clients, &monitors)),
            ["pin", "float-new", "float-old", "never", "tiled"]
        );
    }

    #[test]
    fn fullscreen_window_covers_the_rest_of_its_workspace_only() {
        let monitors = active_monitors(monitors());
        let clients = vec![
            window("behind", 1, 0, r#"{"floating": true}"#),
            window("video", 1, 0, r#"{"fullscreen": 2}"#),
            window("elsewhere", 3, 1, "{}"),
        ];

        assert_eq!(
            apps(&visible_windows(clients, &monitors)),
            ["video", "elsewhere"]
        );
    }

    #[test]
    fn boolean_fullscreen_from_older_hyprland_is_understood() {
        let monitors = active_monitors(monitors());
        let clients = vec![
            window("behind", 1, 0, "{}"),
            window("video", 1, 0, r#"{"fullscreen": true}"#),
        ];

        assert_eq!(apps(&visible_windows(clients, &monitors)), ["video"]);
    }

    #[test]
    fn frames_use_desktop_points_and_fall_back_to_initial_class() {
        let monitors = active_monitors(monitors());
        let clients = vec![window("kitty", 1, 0, r#"{"class": ""}"#)];

        let frames = visible_windows(clients, &monitors);

        assert_eq!(frames.len(), 1);
        assert_eq!(frames[0].app, "kitty");
        assert_eq!(frames[0].title, "t-kitty");
        assert_eq!(
            frames[0].rect,
            Rect::from_corners(Point::new(10.0, 20.0), Point::new(310.0, 220.0))
        );
    }

    #[test]
    fn cursor_position_parses() {
        let cursor: Cursor = serde_json::from_str(r#"{"x": 1280, "y": 720}"#).unwrap();

        assert_eq!((cursor.x, cursor.y), (1280.0, 720.0));
    }
}
