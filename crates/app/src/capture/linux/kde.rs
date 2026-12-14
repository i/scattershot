use std::process::Command;

use scattershot_core::{Point, Rect, Size};
use serde::Deserialize;

use crate::screenshot::Screenshot;

use super::super::{Capture, CaptureError, DisplayCapture};
use super::run;

pub(super) fn grab() -> Result<Capture, CaptureError> {
    let layout = run(
        Command::new("kscreen-doctor")
            .env("QT_QPA_PLATFORM", "wayland")
            .arg("-j"),
        "kscreen-doctor",
        "install KDE's kscreen package",
    )?;
    let Layout { mut outputs } = serde_json::from_slice(&layout).map_err(|error| {
        CaptureError::Failed(format!("could not read KDE display layout: {error}"))
    })?;
    outputs.retain(|output| output.connected && output.enabled != Some(false));
    if outputs.is_empty() {
        return Err(CaptureError::Failed(
            "KDE reports no enabled displays".into(),
        ));
    }
    if outputs.len() > 1 {
        let active = active_output()?;
        let index = outputs
            .iter()
            .position(|output| output.name == active)
            .ok_or_else(layout_changed)?;
        outputs.swap(0, index);
    }

    // Spectacle writes to a file. The Wayland session's private runtime
    // directory keeps intermediate images out of the user's screenshots folder.
    let runtime = std::env::var_os("XDG_RUNTIME_DIR")
        .ok_or_else(|| CaptureError::Failed("XDG_RUNTIME_DIR is not set".into()))?;
    let temp = tempfile::Builder::new()
        .prefix("scattershot-")
        .tempdir_in(runtime)
        .map_err(|error| {
            CaptureError::Failed(format!("could not create capture directory: {error}"))
        })?;
    let path = temp.path().join("capture.png");
    run(
        Command::new("spectacle")
            .env("QT_QPA_PLATFORM", "wayland")
            .args([
                "--new-instance",
                "--background",
                "--nonotify",
                "--delay",
                "0",
                "--fullscreen",
                "--output",
            ])
            .arg(&path),
        "spectacle",
        "install KDE Spectacle",
    )?;
    let image = Screenshot::load(&path).map_err(|error| {
        CaptureError::Failed(format!("could not read Spectacle's capture: {error}"))
    })?;
    split(image, outputs)
}

fn active_output() -> Result<String, CaptureError> {
    #[derive(Deserialize)]
    struct Reply {
        data: [String; 1],
    }

    let output = run(
        Command::new("busctl").args([
            "--user",
            "--json=short",
            "call",
            "org.kde.KWin",
            "/KWin",
            "org.kde.KWin",
            "activeOutputName",
        ]),
        "busctl",
        "needed to query KDE's active display",
    )?;
    let Reply { data: [name] } = serde_json::from_slice(&output).map_err(|error| {
        CaptureError::Failed(format!("could not read KDE's active display: {error}"))
    })?;
    Ok(name)
}

#[derive(Deserialize)]
struct Layout {
    outputs: Vec<Output>,
}

#[derive(Deserialize)]
struct Output {
    name: String,
    connected: bool,
    enabled: Option<bool>,
    pos: Position,
    size: Extent,
    scale: f32,
}

#[derive(Deserialize)]
struct Position {
    x: i32,
    y: i32,
}

#[derive(Deserialize)]
struct Extent {
    width: i32,
    height: i32,
}

impl Output {
    fn logical_size(&self) -> Size {
        // KScreen's pixel size already includes any rotation.
        Size::new(
            self.size.width as f32 / self.scale,
            self.size.height as f32 / self.scale,
        )
    }

    fn into_display(self, scale: f32, image: Screenshot) -> DisplayCapture {
        DisplayCapture {
            origin: Point::new(self.pos.x as f32, self.pos.y as f32),
            size: self.logical_size(),
            scale,
            image,
            windows: Vec::new(),
            output: Some(self.name),
        }
    }
}

fn split(image: Screenshot, mut outputs: Vec<Output>) -> Result<Capture, CaptureError> {
    if outputs.len() == 1 {
        let output = outputs.pop().expect("one enabled output");
        if (image.width as i64, image.height as i64)
            != (i64::from(output.size.width), i64::from(output.size.height))
        {
            return Err(layout_changed());
        }
        let scale = output.scale;
        return Ok(Capture {
            displays: vec![output.into_display(scale, image)],
        });
    }

    // Spectacle's fullscreen PNG is laid out in logical desktop coordinates.
    // It keeps a shared native scale or uses the next integer above the largest
    // scale when the outputs differ.
    let first = outputs[0].scale;
    let scale = if outputs.iter().all(|output| output.scale == first) {
        first
    } else {
        outputs
            .iter()
            .map(|output| output.scale)
            .fold(first, f32::max)
            .ceil()
    };
    let bounds = outputs.iter().fold(Size::new(0.0, 0.0), |bounds, output| {
        let size = output.logical_size();
        Size::new(
            bounds.width.max(output.pos.x as f32 + size.width),
            bounds.height.max(output.pos.y as f32 + size.height),
        )
    });
    if (
        (bounds.width * scale).round(),
        (bounds.height * scale).round(),
    ) != (image.width as f32, image.height as f32)
    {
        return Err(layout_changed());
    }
    let displays = outputs
        .into_iter()
        .map(|output| {
            let size = output.logical_size();
            let x = (output.pos.x as f32 * scale).round();
            let y = (output.pos.y as f32 * scale).round();
            let right = (x + (size.width * scale).round()).min(image.width as f32);
            let bottom = (y + (size.height * scale).round()).min(image.height as f32);
            let rect = Rect::from_corners(Point::new(x, y), Point::new(right, bottom));
            output.into_display(scale, image.crop(rect, String::new()))
        })
        .collect();
    Ok(Capture { displays })
}

fn layout_changed() -> CaptureError {
    CaptureError::Failed("Spectacle's capture doesn't match KDE's display layout; capture again after the layout settles".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_mixed_scale_capture_at_the_mapped_output_origins() {
        let mut rgba = Vec::new();
        for y in 0..8 {
            for x in 0..12 {
                rgba.extend_from_slice(&[x, y, 0, 255]);
            }
        }
        let image = Screenshot {
            name: String::new(),
            width: 12,
            height: 8,
            rgba,
        };
        let layout: Layout = serde_json::from_str(r#"{"outputs":[
            {"name":"right","connected":true,"pos":{"x":4,"y":1},"size":{"width":2,"height":3},"scale":1},
            {"name":"left","connected":true,"pos":{"x":0,"y":0},"size":{"width":5,"height":5},"scale":1.25}
        ]}"#).unwrap();
        let capture = split(image, layout.outputs).unwrap();
        let [right, left] = capture.displays.as_slice() else {
            panic!("expected both displays")
        };
        assert_eq!(right.output.as_deref(), Some("right"));
        assert_eq!((right.scale, left.scale), (2.0, 2.0));
        assert_eq!((right.image.width, right.image.height), (4, 6));
        assert_eq!((left.image.width, left.image.height), (8, 8));
        assert_eq!(&right.image.rgba[..4], &[8, 2, 0, 255]);
        assert_eq!(
            &right.image.rgba[right.image.rgba.len() - 4..],
            &[11, 7, 0, 255]
        );
        assert_eq!(&left.image.rgba[..4], &[0, 0, 0, 255]);
        assert_eq!(
            &left.image.rgba[left.image.rgba.len() - 4..],
            &[7, 7, 0, 255]
        );
    }
}
