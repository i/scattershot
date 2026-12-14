mod hyprland;

mod kde;

mod x11;

use std::io::{self, ErrorKind};
use std::process::Command;

use scattershot_core::{Point, Rect, Size};

use super::{Capture, CaptureError, WindowFrame};

pub(crate) fn is_wayland() -> bool {
    ["WAYLAND_DISPLAY", "WAYLAND_SOCKET"]
        .into_iter()
        .any(|key| std::env::var_os(key).is_some_and(|value| !value.is_empty()))
}

pub fn grab() -> Result<Capture, CaptureError> {
    let mut capture = if !is_wayland() {
        x11::grab()?
    } else if std::env::var_os("HYPRLAND_INSTANCE_SIGNATURE").is_some_and(|value| !value.is_empty())
    {
        hyprland::grab()?
    } else if std::env::var("XDG_CURRENT_DESKTOP").is_ok_and(|desktop| {
        desktop
            .split(':')
            .any(|name| name.eq_ignore_ascii_case("KDE"))
    }) {
        kde::grab()?
    } else {
        return Err(CaptureError::Failed(
            "Wayland screen capture currently supports Hyprland and KDE Plasma; use `scattershot edit <image.png>` to open a PNG on other compositors".into(),
        ));
    };
    let now = jiff::Zoned::now();
    let stamp = now.strftime("%Y-%m-%d %H:%M:%S");
    for display in &mut capture.displays {
        display.image.name = match &display.output {
            Some(output) => format!("Capture {stamp} ({output})"),
            None => format!("Capture {stamp}"),
        };
    }
    Ok(capture)
}

fn run(command: &mut Command, program: &str, missing_hint: &str) -> Result<Vec<u8>, CaptureError> {
    let output = command
        .output()
        .map_err(|error| spawn_error(program, missing_hint, &error))?;
    if output.status.success() {
        return Ok(output.stdout);
    }
    let stderr = String::from_utf8_lossy(&output.stderr);
    Err(CaptureError::Failed(format!(
        "{program} failed ({}): {}",
        output.status,
        stderr.trim()
    )))
}

fn spawn_error(program: &str, missing_hint: &str, error: &io::Error) -> CaptureError {
    if error.kind() == ErrorKind::NotFound {
        CaptureError::Failed(format!("{program} was not found on PATH: {missing_hint}"))
    } else {
        CaptureError::Failed(format!("could not run {program}: {error}"))
    }
}

fn frames_on_display(
    windows: &[WindowFrame],
    origin: Point,
    scale: f32,
    pixels: Size,
) -> Vec<WindowFrame> {
    let to_pixel = |point: Point| {
        Point::new(
            ((point.x - origin.x) * scale)
                .round()
                .clamp(0.0, pixels.width),
            ((point.y - origin.y) * scale)
                .round()
                .clamp(0.0, pixels.height),
        )
    };
    windows
        .iter()
        .filter_map(|window| {
            let min = to_pixel(window.rect.min());
            let max = to_pixel(window.rect.max());
            (min.x < max.x && min.y < max.y).then(|| WindowFrame {
                rect: Rect::from_corners(min, max),
                app: window.app.clone(),
                title: window.title.clone(),
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clips_spanning_windows_on_a_scaled_display_without_changing_stacking() {
        let window = |name: &str, min, max| WindowFrame {
            rect: Rect::from_corners(min, max),
            app: name.into(),
            title: String::new(),
        };
        let windows = [
            window("front", Point::new(-75.0, 25.0), Point::new(5.0, 110.0)),
            window("offscreen", Point::new(0.0, 0.0), Point::new(20.0, 20.0)),
            window("back", Point::new(-105.0, 10.0), Point::new(-50.0, 65.0)),
        ];
        let frames = frames_on_display(
            &windows,
            Point::new(-100.0, 20.0),
            1.5,
            Size::new(150.0, 120.0),
        );
        assert_eq!(
            frames,
            [
                window("front", Point::new(38.0, 8.0), Point::new(150.0, 120.0)),
                window("back", Point::new(0.0, 0.0), Point::new(75.0, 68.0)),
            ]
        );
    }
}
