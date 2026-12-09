mod capture;
mod capture_session;
mod cli;
mod clipboard;
mod crop;
mod daemon;
mod editor;
mod export;
mod ocr;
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
    report(open_editor(screenshot, out, false))
}

fn open_editor(screenshot: Screenshot, out: PathBuf, focus_after_capture: bool) -> eframe::Result {
    let title = format!("Scattershot - {}", screenshot.name);
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(&title)
            .with_inner_size([1280.0, 860.0])
            .with_min_inner_size([640.0, 400.0]),
        ..Default::default()
    };
    eframe::run_native(
        &title,
        options,
        Box::new(move |creation| {
            // The editor's own zoom lives on the canvas; egui's keyboard zoom
            // would rescale the toolbar instead and takes Cmd+0 from "fit".
            creation
                .egui_ctx
                .options_mut(|options| options.zoom_with_keyboard = false);
            Ok(Box::new(EditorApp {
                editor: Editor::new(screenshot, out),
                focus_after_capture,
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
    focus_after_capture: bool,
}

impl eframe::App for EditorApp {
    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        if self.focus_after_capture {
            self.focus_after_capture = !capture_session::focus_window(frame);
            if self.focus_after_capture {
                ui.ctx().request_repaint();
            }
        }
        self.editor.ui(ui);
    }
}
