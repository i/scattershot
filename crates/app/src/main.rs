mod cli;
mod clipboard;
mod editor;
mod export;
mod ocr;
mod screenshot;

use std::process::ExitCode;

use clap::Parser;

use crate::cli::{Cli, Command};
use crate::editor::Editor;
use crate::screenshot::Screenshot;

fn main() -> ExitCode {
    let cli = Cli::parse();
    match cli.command {
        Command::Edit { image, out } => edit(&image, out),
    }
}

fn edit(image: &std::path::Path, out: std::path::PathBuf) -> ExitCode {
    let screenshot = match Screenshot::load(image) {
        Ok(screenshot) => screenshot,
        Err(error) => {
            eprintln!("scattershot: cannot open {}: {error}", image.display());
            return ExitCode::FAILURE;
        }
    };

    let title = format!(
        "Scattershot - {}",
        screenshot.path.file_name().map_or_else(
            || screenshot.path.display().to_string(),
            |name| name.to_string_lossy().into_owned()
        )
    );
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(&title)
            .with_inner_size([1280.0, 860.0])
            .with_min_inner_size([640.0, 400.0]),
        ..Default::default()
    };
    let result = eframe::run_native(
        &title,
        options,
        Box::new(move |creation| {
            // The editor's own zoom lives on the canvas; egui's keyboard zoom
            // would rescale the toolbar instead and takes Cmd+0 from "fit".
            creation
                .egui_ctx
                .options_mut(|options| options.zoom_with_keyboard = false);
            Ok(Box::new(EditorApp(Editor::new(screenshot, out))))
        }),
    );

    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("scattershot: {error}");
            ExitCode::FAILURE
        }
    }
}

struct EditorApp(Editor);

impl eframe::App for EditorApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.0.ui(ui);
    }
}
