use std::fs::{self, File};
use std::io::{self, BufWriter, Write};
use std::path::{Path, PathBuf};

use scattershot_core::{Document, SavedFiles, Spec, prompt_markdown};
use scattershot_render::Pixmap;

use crate::screenshot::Screenshot;

pub struct Saved {
    pub image: PathBuf,
    pub prompt: String,
}

pub fn render(screenshot: &Screenshot, document: &Document) -> Pixmap {
    scattershot_render::output(document, &screenshot.rgba)
}

pub fn copy_prompt(document: &Document) -> String {
    prompt_markdown(&Spec::new(document), None)
}

/// Writes a timestamped PNG with the Markdown prompt in its Description metadata.
pub fn save(annotated: &Pixmap, document: &Document, root: &Path) -> io::Result<Saved> {
    let stamp = jiff::Zoned::now().strftime("%Y-%m-%d_%H-%M-%S").to_string();
    save_at(annotated, document, root, &stamp)
}

fn save_at(annotated: &Pixmap, document: &Document, root: &Path, stamp: &str) -> io::Result<Saved> {
    fs::create_dir_all(root)?;
    let root = root.canonicalize()?;
    for attempt in 1.. {
        let name = if attempt == 1 {
            format!("{stamp}.png")
        } else {
            format!("{stamp}-{attempt}.png")
        };
        let image = root.join(&name);
        let mut file = match File::create_new(&image) {
            Ok(file) => file,
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error),
        };
        let files = SavedFiles {
            directory: &root,
            annotated: &name,
        };
        let prompt = prompt_markdown(&Spec::new(document), Some(&files));
        if let Err(error) = write_png(BufWriter::new(&mut file), annotated, &prompt) {
            drop(file);
            let _ = fs::remove_file(&image);
            return Err(error);
        }
        return Ok(Saved { image, prompt });
    }
    unreachable!("the attempt counter is unbounded")
}

pub(crate) fn write_png(output: impl Write, annotated: &Pixmap, prompt: &str) -> io::Result<()> {
    let mut encoder = png::Encoder::new(output, annotated.width(), annotated.height());
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.add_itxt_chunk("Description".into(), prompt.into())?;
    let mut writer = encoder.write_header()?;
    writer.write_image_data(&annotated.clone().take_demultiplied())?;
    writer.finish()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::io::BufReader;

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
        let mut screenshot =
            image::RgbaImage::from_pixel(40, 30, image::Rgba([250, 250, 250, 255]));
        screenshot.put_pixel(0, 0, image::Rgba([126, 60, 30, 85]));
        screenshot.save(&path).unwrap();
        Screenshot::load(&path).unwrap()
    }

    #[test]
    fn saves_the_annotated_image_with_a_unicode_prompt_in_its_metadata() {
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
                text: "Aligner — 日本語".to_owned(),
            },
        );

        let annotated = render(&screenshot, &document);
        let root = temp.0.join("out");
        let saved = save(&annotated, &document, &root).unwrap();
        let root = root.canonicalize().unwrap();
        assert_eq!(saved.image.parent(), Some(root.as_path()));
        assert_eq!(saved.image.extension().unwrap(), "png");
        assert!(saved.prompt.contains(saved.image.to_str().unwrap()));
        assert!(
            saved
                .prompt
                .contains("Written on the image:\n- At (10, 10): Aligner — 日本語")
        );
        let file = BufReader::new(File::open(&saved.image).unwrap());
        let reader = png::Decoder::new(file).read_info().unwrap();
        let description = reader
            .info()
            .utf8_text
            .iter()
            .find(|chunk| chunk.keyword == "Description")
            .unwrap();
        assert_eq!(description.get_text().unwrap(), saved.prompt);
        let decoded = image::open(saved.image).unwrap().into_rgba8();
        assert_eq!(decoded.dimensions(), (40, 30));
        assert_eq!(decoded.into_raw(), annotated.take_demultiplied());
    }

    #[test]
    fn saves_in_the_same_second_keep_each_png_and_leave_existing_files_alone() {
        let temp = TempDir::new("save-twice");
        let root = temp.0.canonicalize().unwrap();
        let stamp = "2026-12-08_10-11-12";
        let existing_image = root.join(format!("{stamp}.png"));
        fs::write(&existing_image, b"existing PNG").unwrap();

        let screenshot = screenshot_in(&root);
        let document = Document::new(screenshot.width, screenshot.height);
        let annotated = render(&screenshot, &document);
        let first = save_at(&annotated, &document, &root, stamp).unwrap();
        let second = save_at(&annotated, &document, &root, stamp).unwrap();

        for (saved, suffix) in [(first, 2), (second, 3)] {
            let image = root.join(format!("{stamp}-{suffix}.png"));
            assert_eq!(saved.image, image);
            assert!(image.is_file());
            assert!(saved.prompt.contains(image.to_str().unwrap()));
        }
        assert_eq!(fs::read(&existing_image).unwrap(), b"existing PNG");
    }
}
