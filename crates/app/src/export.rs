use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use scattershot_core::{Document, SavedFiles, Spec, prompt_markdown};
use scattershot_render::Pixmap;

use crate::screenshot::Screenshot;

const ANNOTATED: &str = "annotated.png";
const PROMPT: &str = "prompt.md";

pub struct Saved {
    pub directory: PathBuf,
    pub prompt: String,
    pub annotated: Pixmap,
}

pub fn render(screenshot: &Screenshot, document: &Document) -> Pixmap {
    scattershot_render::output(document, &screenshot.rgba)
}

pub fn copy_prompt(document: &Document) -> String {
    prompt_markdown(&Spec::new(document), None)
}

/// Writes the output image and prompt into a new timestamped folder.
pub fn save(screenshot: &Screenshot, document: &Document, root: &Path) -> io::Result<Saved> {
    let stamp = jiff::Zoned::now().strftime("%Y-%m-%d_%H-%M-%S").to_string();
    let directory = new_save_directory(root, &stamp)?;
    let annotated = render(screenshot, document);
    let png = annotated.encode_png().map_err(io::Error::other)?;
    fs::write(directory.join(ANNOTATED), png)?;

    let files = SavedFiles {
        directory: &directory,
        annotated: ANNOTATED,
    };
    let prompt = prompt_markdown(&Spec::new(document), Some(&files));
    fs::write(directory.join(PROMPT), &prompt)?;

    Ok(Saved {
        directory,
        prompt,
        annotated,
    })
}

fn new_save_directory(root: &Path, stamp: &str) -> io::Result<PathBuf> {
    fs::create_dir_all(root)?;
    let root = root.canonicalize()?;
    // Two saves in the same second get a suffix rather than overwriting.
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
    use scattershot_core::{Color, Point, Shape, Style};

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
    fn saves_the_annotated_image_and_prompt() {
        let temp = TempDir::new("save-files");
        let screenshot = screenshot_in(&temp.0);
        let mut document = Document::new(screenshot.width, screenshot.height);
        document.add(
            Style {
                color: Color::rgb(255, 0, 0),
                size: 2.0,
            },
            Shape::Text {
                origin: Point::new(10.0, 10.0),
                text: "Misaligned".to_owned(),
            },
        );

        let saved = save(&screenshot, &document, &temp.0.join("out")).unwrap();

        let mut files: Vec<_> = fs::read_dir(&saved.directory)
            .unwrap()
            .map(|entry| entry.unwrap().file_name())
            .collect();
        files.sort_unstable();
        assert_eq!(files, [ANNOTATED, PROMPT]);

        let annotated_path = saved.directory.join(ANNOTATED);
        assert!(saved.prompt.contains(&annotated_path.display().to_string()));
        assert!(
            saved
                .prompt
                .contains("Written on the image:\n- At (10, 10): Misaligned")
        );
        assert_eq!(
            fs::read_to_string(saved.directory.join(PROMPT)).unwrap(),
            saved.prompt
        );
        let annotated = image::open(annotated_path).unwrap();
        assert_eq!((annotated.width(), annotated.height()), (40, 30));
    }

    #[test]
    fn saves_in_the_same_second_get_their_own_folders() {
        let temp = TempDir::new("save-twice");
        let root = temp.0.join("out");
        let stamp = "2026-12-08_10-11-12";

        let first = new_save_directory(&root, stamp).unwrap();
        let second = new_save_directory(&root, stamp).unwrap();

        assert!(first.ends_with(stamp));
        assert!(second.ends_with("2026-12-08_10-11-12-2"));
        assert!(first.is_dir());
        assert!(second.is_dir());
    }
}
