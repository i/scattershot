use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use scattershot_core::{Document, Spec, prompt_markdown};

use crate::screenshot::Screenshot;

const ORIGINAL: &str = "original.png";
const ANNOTATED: &str = "annotated.png";
const SPEC: &str = "scattershot.json";
const PROMPT: &str = "prompt.md";

pub struct Export {
    pub directory: PathBuf,
    pub prompt: String,
}

/// Writes the original, the annotated composite, the spec and the prompt into
/// a new folder under `root`, named for the local time so exports sort in the
/// order they were made.
pub fn export(screenshot: &Screenshot, document: &Document, root: &Path) -> io::Result<Export> {
    let stamp = jiff::Zoned::now().strftime("%Y-%m-%d_%H-%M-%S").to_string();
    let directory = new_export_directory(root, &stamp)?;
    fs::copy(&screenshot.path, directory.join(ORIGINAL))?;

    let annotated = scattershot_render::composite(document, &screenshot.rgba)
        .encode_png()
        .map_err(io::Error::other)?;
    fs::write(directory.join(ANNOTATED), annotated)?;

    let spec = Spec::new(document, ORIGINAL, ANNOTATED);
    let json = serde_json::to_string_pretty(&spec).map_err(io::Error::other)?;
    fs::write(directory.join(SPEC), json + "\n")?;

    let prompt = prompt_markdown(&spec, &directory, SPEC);
    fs::write(directory.join(PROMPT), &prompt)?;

    Ok(Export { directory, prompt })
}

/// The composite as straight RGBA, for the clipboard.
pub fn annotated_rgba(screenshot: &Screenshot, document: &Document) -> Vec<u8> {
    scattershot_render::composite(document, &screenshot.rgba)
        .pixels()
        .iter()
        .flat_map(|pixel| {
            let color = pixel.demultiply();
            [color.red(), color.green(), color.blue(), color.alpha()]
        })
        .collect()
}

fn new_export_directory(root: &Path, stamp: &str) -> io::Result<PathBuf> {
    fs::create_dir_all(root)?;
    let root = root.canonicalize()?;
    // Two exports in the same second get a suffix rather than overwriting.
    for attempt in 1.. {
        let directory = if attempt == 1 {
            root.join(stamp)
        } else {
            root.join(format!("{stamp}-{attempt}"))
        };
        match fs::create_dir(&directory) {
            Ok(()) => return Ok(directory),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error),
        }
    }
    unreachable!("the attempt counter is unbounded")
}

#[cfg(test)]
mod tests {
    use scattershot_core::{Color, NoteTarget, Point, Shape, Style};

    use super::*;

    struct TempDir(PathBuf);

    impl TempDir {
        fn new(name: &str) -> Self {
            let path =
                std::env::temp_dir().join(format!("scattershot-{name}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&path);
            fs::create_dir_all(&path).unwrap();
            Self(path)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn screenshot_in(directory: &Path) -> Screenshot {
        let path = directory.join("input.png");
        image::RgbaImage::from_pixel(40, 30, image::Rgba([250, 250, 250, 255]))
            .save(&path)
            .unwrap();
        Screenshot::load(&path).unwrap()
    }

    #[test]
    fn writes_every_file_the_prompt_names() {
        let temp = TempDir::new("export-files");
        let screenshot = screenshot_in(&temp.0);
        let mut document = Document::new(screenshot.width, screenshot.height);
        document.add(
            Style {
                color: Color::rgb(255, 0, 0),
                size: 2.0,
            },
            Shape::Note {
                target: NoteTarget::Point(Point::new(10.0, 10.0)),
                comment: "Misaligned".to_owned(),
            },
        );

        let export = export(&screenshot, &document, &temp.0.join("out")).unwrap();

        for name in [ORIGINAL, ANNOTATED, SPEC] {
            let path = export.directory.join(name);
            assert!(path.is_file(), "{name} was written");
            assert!(
                export.prompt.contains(&path.display().to_string()),
                "the prompt names {name}"
            );
        }
        assert_eq!(
            fs::read_to_string(export.directory.join(PROMPT)).unwrap(),
            export.prompt
        );
        let annotated = image::open(export.directory.join(ANNOTATED)).unwrap();
        assert_eq!((annotated.width(), annotated.height()), (40, 30));
    }

    #[test]
    fn exports_in_the_same_second_get_their_own_folders() {
        let temp = TempDir::new("export-twice");
        let root = temp.0.join("out");
        let stamp = "2026-12-08_10-11-12";

        let first = new_export_directory(&root, stamp).unwrap();
        let second = new_export_directory(&root, stamp).unwrap();

        assert!(first.ends_with(stamp));
        assert!(second.ends_with("2026-12-08_10-11-12-2"));
        assert!(first.is_dir());
        assert!(second.is_dir());
    }
}
