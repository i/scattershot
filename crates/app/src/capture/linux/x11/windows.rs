//! The application windows on the current workspace, front to back, in root
//! window coordinates.

use scattershot_core::{Point, Rect};
use x11rb::connection::Connection;
use x11rb::errors::ReplyError;
use x11rb::protocol::xproto::{Atom, AtomEnum, ConnectionExt as _, MapState, Window, WindowClass};

use crate::capture::WindowFrame;

x11rb::atom_manager! {
    Atoms: AtomsCookie {
        UTF8_STRING,
        _NET_CLIENT_LIST_STACKING,
        _NET_CURRENT_DESKTOP,
        _NET_FRAME_EXTENTS,
        _NET_WM_DESKTOP,
        _NET_WM_NAME,
        _NET_WM_STATE,
        _NET_WM_STATE_HIDDEN,
        _NET_WM_WINDOW_TYPE,
        _NET_WM_WINDOW_TYPE_DESKTOP,
        _NET_WM_WINDOW_TYPE_DOCK,
    }
}

/// `_NET_WM_DESKTOP` value of a window shown on every workspace.
const ALL_DESKTOPS: u32 = 0xffff_ffff;

/// Long enough for any window list or title a window manager publishes.
const PROPERTY_WORDS: u32 = 1 << 16;

/// What decides whether a window is visible to the user right now.
#[derive(Debug, Default, PartialEq)]
struct Visibility {
    minimized: bool,
    /// A panel or the desktop background, not a window to select.
    shell: bool,
    desktop: Option<u32>,
}

impl Visibility {
    fn is_shown(&self, current_desktop: Option<u32>) -> bool {
        let on_current_desktop = match (self.desktop, current_desktop) {
            (Some(desktop), Some(current)) => desktop == ALL_DESKTOPS || desktop == current,
            _ => true,
        };
        !self.minimized && !self.shell && on_current_desktop
    }
}

/// The window's outer rectangle: client area plus border and the window
/// manager's decorations.
fn outer_rect(origin: (i32, i32), size: (u16, u16), border: u16, extents: [u32; 4]) -> Rect {
    let [left, right, top, bottom] = extents.map(|extent| extent as f32);
    let border = f32::from(border);
    let min = Point::new(
        origin.0 as f32 - border - left,
        origin.1 as f32 - border - top,
    );
    let max = Point::new(
        origin.0 as f32 + f32::from(size.0) + border + right,
        origin.1 as f32 + f32::from(size.1) + border + bottom,
    );
    Rect::from_corners(min, max)
}

/// The application name from `WM_CLASS` ("instance\0Class\0"): the class,
/// which window managers capitalize for display.
fn app_name(wm_class: &[u8]) -> String {
    let mut names = wm_class
        .split(|&byte| byte == 0)
        .filter(|name| !name.is_empty());
    let instance = names.next();
    let class = names.next().or(instance);
    class
        .map(|name| String::from_utf8_lossy(name).into_owned())
        .unwrap_or_default()
}

/// Visible windows, frontmost first. Windows come from the window
/// manager's stacking list; without one (a bare X server) the root's
/// top-level children stand in.
pub(super) fn query(conn: &impl Connection, root: Window) -> Result<Vec<WindowFrame>, ReplyError> {
    let atoms = Atoms::new(conn)?.reply()?;
    let current_desktop = cardinals(conn, root, atoms._NET_CURRENT_DESKTOP, AtomEnum::CARDINAL)?
        .first()
        .copied();

    let stacking = cardinals(
        conn,
        root,
        atoms._NET_CLIENT_LIST_STACKING,
        AtomEnum::WINDOW,
    )?;
    let mut bottom_to_top = if stacking.is_empty() {
        conn.query_tree(root)?.reply()?.children
    } else {
        stacking
    };
    bottom_to_top.reverse();

    let mut frames = Vec::new();
    for window in bottom_to_top {
        // A window can be destroyed between listing and inspecting it.
        if let Ok(Some(frame)) = frame_of(conn, &atoms, root, window, current_desktop) {
            frames.push(frame);
        }
    }
    Ok(frames)
}

fn frame_of(
    conn: &impl Connection,
    atoms: &Atoms,
    root: Window,
    window: Window,
    current_desktop: Option<u32>,
) -> Result<Option<WindowFrame>, ReplyError> {
    let attributes = conn.get_window_attributes(window)?.reply()?;
    if attributes.map_state != MapState::VIEWABLE
        || attributes.class != WindowClass::INPUT_OUTPUT
        || attributes.override_redirect
    {
        return Ok(None);
    }
    let visibility = visibility(conn, atoms, window)?;
    if !visibility.is_shown(current_desktop) {
        return Ok(None);
    }

    let geometry = conn.get_geometry(window)?.reply()?;
    let origin = conn.translate_coordinates(window, root, 0, 0)?.reply()?;
    let extents = match cardinals(conn, window, atoms._NET_FRAME_EXTENTS, AtomEnum::CARDINAL)?[..] {
        [left, right, top, bottom] => [left, right, top, bottom],
        _ => [0; 4],
    };
    let rect = outer_rect(
        (i32::from(origin.dst_x), i32::from(origin.dst_y)),
        (geometry.width, geometry.height),
        geometry.border_width,
        extents,
    );
    if rect.width() <= 0.0 || rect.height() <= 0.0 {
        return Ok(None);
    }

    let wm_class = text(
        conn,
        window,
        AtomEnum::WM_CLASS.into(),
        AtomEnum::STRING.into(),
    )?;
    Ok(Some(WindowFrame {
        rect,
        app: app_name(&wm_class),
        title: title(conn, atoms, window)?,
    }))
}

fn visibility(
    conn: &impl Connection,
    atoms: &Atoms,
    window: Window,
) -> Result<Visibility, ReplyError> {
    let state = cardinals(conn, window, atoms._NET_WM_STATE, AtomEnum::ATOM)?;
    let types = cardinals(conn, window, atoms._NET_WM_WINDOW_TYPE, AtomEnum::ATOM)?;
    let desktop = cardinals(conn, window, atoms._NET_WM_DESKTOP, AtomEnum::CARDINAL)?
        .first()
        .copied();
    Ok(Visibility {
        minimized: state.contains(&atoms._NET_WM_STATE_HIDDEN),
        shell: types.iter().any(|&kind| {
            kind == atoms._NET_WM_WINDOW_TYPE_DOCK || kind == atoms._NET_WM_WINDOW_TYPE_DESKTOP
        }),
        desktop,
    })
}

fn title(conn: &impl Connection, atoms: &Atoms, window: Window) -> Result<String, ReplyError> {
    let utf8_title = text(conn, window, atoms._NET_WM_NAME, atoms.UTF8_STRING)?;
    let raw = if utf8_title.is_empty() {
        text(conn, window, AtomEnum::WM_NAME.into(), AtomEnum::ANY.into())?
    } else {
        utf8_title
    };
    Ok(String::from_utf8_lossy(&raw).into_owned())
}

/// A property made of 32-bit items (cardinals, atoms or windows); empty
/// when the window doesn't have it.
fn cardinals(
    conn: &impl Connection,
    window: Window,
    property: Atom,
    kind: AtomEnum,
) -> Result<Vec<u32>, ReplyError> {
    let reply = conn
        .get_property(false, window, property, kind, 0, PROPERTY_WORDS)?
        .reply()?;
    Ok(reply.value32().map(Iterator::collect).unwrap_or_default())
}

/// A text property's bytes; empty when the window doesn't have it.
fn text(
    conn: &impl Connection,
    window: Window,
    property: Atom,
    kind: Atom,
) -> Result<Vec<u8>, ReplyError> {
    Ok(conn
        .get_property(false, window, property, kind, 0, PROPERTY_WORDS)?
        .reply()?
        .value)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn minimized_shell_and_other_workspace_windows_are_hidden() {
        let shown = Visibility::default();
        let minimized = Visibility {
            minimized: true,
            ..Visibility::default()
        };
        let panel = Visibility {
            shell: true,
            ..Visibility::default()
        };
        let elsewhere = Visibility {
            desktop: Some(2),
            ..Visibility::default()
        };

        assert!(shown.is_shown(Some(0)));
        assert!(!minimized.is_shown(Some(0)));
        assert!(!panel.is_shown(Some(0)));
        assert!(!elsewhere.is_shown(Some(0)));
    }

    #[test]
    fn sticky_windows_and_unknown_workspaces_are_shown() {
        let sticky = Visibility {
            desktop: Some(ALL_DESKTOPS),
            ..Visibility::default()
        };
        let pinned = Visibility {
            desktop: Some(3),
            ..Visibility::default()
        };

        assert!(sticky.is_shown(Some(1)));
        assert!(pinned.is_shown(None));
        assert!(pinned.is_shown(Some(3)));
    }

    #[test]
    fn decorations_and_border_widen_the_client_rect() {
        let rect = outer_rect((100, 50), (200, 100), 1, [4, 4, 30, 4]);

        assert_eq!(rect.min(), Point::new(95.0, 19.0));
        assert_eq!(rect.max(), Point::new(305.0, 155.0));
    }

    #[test]
    fn the_app_is_the_window_class_not_the_instance() {
        assert_eq!(app_name(b"firefox\0Firefox\0"), "Firefox");
        assert_eq!(app_name(b"xterm\0"), "xterm");
        assert_eq!(app_name(b""), "");
    }
}
