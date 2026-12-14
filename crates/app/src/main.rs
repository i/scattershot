#[cfg(target_os = "macos")]
mod bundle;
mod capture;
mod capture_session;
mod cli;
mod clipboard;
mod config;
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
use crate::config::command::{self, Mode};
use crate::config::{ConfigFile, EditorSettings};
use crate::editor::Editor;
use crate::screenshot::Screenshot;

fn main() -> ExitCode {
    #[cfg(target_os = "macos")]
    if bundle::launched_as_app() {
        bundle::prepare();
        return report(daemon::run(None, None));
    }
    let cli = Cli::parse();
    match cli.command {
        Command::Edit { image, out } => edit(&image, out),
        Command::Capture { out } => report(editor_settings(out).and_then(capture_session::run)),
        Command::Daemon { hotkey, out } => report(daemon::run(hotkey, out)),
        #[cfg(target_os = "macos")]
        Command::RecognizeText => report(ocr::serve()),
        #[cfg(target_os = "linux")]
        Command::ServeClipboard => report(clipboard::serve()),
        Command::Config {
            path,
            check,
            template,
        } => {
            let mode = if path {
                Mode::Path
            } else if check {
                Mode::Check
            } else if template {
                Mode::Template
            } else {
                Mode::Edit
            };
            report(command::run(mode).map(|message| print!("{message}")))
        }
    }
}

fn editor_settings(out: Option<PathBuf>) -> Result<EditorSettings, String> {
    let mut settings = ConfigFile::for_user()?.load_or_default().editor;
    settings.override_output(out.as_deref());
    Ok(settings)
}

fn edit(image: &Path, out: Option<PathBuf>) -> ExitCode {
    let screenshot = match Screenshot::load(image) {
        Ok(screenshot) => screenshot,
        Err(error) => {
            eprintln!("scattershot: cannot open {}: {error}", image.display());
            return ExitCode::FAILURE;
        }
    };
    report(
        editor_settings(out).and_then(|settings| {
            open_editor(screenshot, settings).map_err(|error| error.to_string())
        }),
    )
}

fn open_editor(screenshot: Screenshot, settings: EditorSettings) -> eframe::Result {
    let title = format!("Scattershot - {}", screenshot.name);
    let options = eframe::NativeOptions {
        viewport: capture_session::file_editor_viewport(&title, &screenshot)
            .with_icon(capture_session::app_icon()),
        ..Default::default()
    };
    eframe::run_native(
        &title,
        options,
        Box::new(move |creation| {
            capture_session::configure_context(&creation.egui_ctx);
            Ok(Box::new(EditorApp {
                editor: Editor::new(screenshot, settings),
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
