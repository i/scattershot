mod capture;
mod capture_session;
mod cli;
mod clipboard;
mod crop;
mod daemon;
mod editor;
mod export;
mod ocr;
#[cfg(test)]
mod readme_assets;
mod screenshot;

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::Parser;

use crate::cli::{Cli, Command};
use crate::editor::Editor;
use crate::screenshot::Screenshot;

fn main() -> ExitCode {
    let cli = Cli::parse();
    match cli.command {
        Command::Edit { image, out } => edit(&image, out),
        Command::Capture { out } => report(capture_session::run(out)),
        Command::Daemon { hotkey, out } => report(daemon::run(hotkey, out)),
    }
}

fn edit(image: &Path, out: PathBuf) -> ExitCode {
    let screenshot = match Screenshot::load(image) {
        Ok(screenshot) => screenshot,
        Err(error) => {
            eprintln!("scattershot: cannot open {}: {error}", image.display());
            return ExitCode::FAILURE;
        }
    };
    report(open_editor(screenshot, out))
}

fn open_editor(screenshot: Screenshot, out: PathBuf) -> eframe::Result {
    let title = format!("Scattershot - {}", screenshot.name);
    let options = eframe::NativeOptions {
        viewport: capture_session::file_editor_viewport(&title, &screenshot),
        ..Default::default()
    };
    eframe::run_native(
        &title,
        options,
        Box::new(move |creation| {
            capture_session::configure_context(&creation.egui_ctx);
            Ok(Box::new(EditorApp {
                editor: Editor::new(screenshot, out),
            }))
        }),
    )
}

fn report<E: std::fmt::Display>(result: Result<(), E>) -> ExitCode {
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("scattershot: {error}");
            ExitCode::FAILURE
        }
    }
}

struct EditorApp {
    editor: Editor,
}

impl eframe::App for EditorApp {
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        capture_session::TRANSPARENT
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        capture_session::prepare_editor(ui);
        self.editor.ui(ui);
    }
}
