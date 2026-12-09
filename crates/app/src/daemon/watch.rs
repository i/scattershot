use std::fs;
use std::io;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, mpsc};
use std::thread::{self, JoinHandle};
use std::time::{Duration, SystemTime};

use egui::{Context, ViewportId};

use crate::config::{Config, ConfigFile};

const POLL_INTERVAL: Duration = Duration::from_secs(1);

pub(super) enum Update {
    Reload(Result<Config, String>),
    Quit,
}

struct Watch {
    file: ConfigFile,
    modified: Result<Option<SystemTime>, String>,
}

impl Watch {
    fn start(file: ConfigFile) -> (Self, Config) {
        if let Err(error) = file.ensure_exists() {
            eprintln!("scattershot: {error}");
        }
        let watch = Self::new(file);
        let config = watch.file.load_or_default();
        (watch, config)
    }

    fn new(file: ConfigFile) -> Self {
        Self {
            modified: modified(&file),
            file,
        }
    }

    fn poll(&mut self) -> Option<Result<Config, String>> {
        let current = modified(&self.file);
        if self.modified == current {
            return None;
        }
        self.modified = current;
        Some(match &self.modified {
            Ok(_) => self.file.load(),
            Err(error) => Err(self.file.error(1, error)),
        })
    }
}

fn modified(file: &ConfigFile) -> Result<Option<SystemTime>, String> {
    match fs::metadata(file.path()).and_then(|metadata| metadata.modified()) {
        Ok(modified) => Ok(Some(modified)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error.to_string()),
    }
}

pub(super) struct Monitor {
    stop: mpsc::Sender<()>,
    thread: Option<JoinHandle<()>>,
    _shutdown: Shutdown,
}

impl Monitor {
    pub(super) fn start(
        file: ConfigFile,
        ctx: Context,
    ) -> Result<(Self, mpsc::Receiver<Update>, Config), String> {
        let shutdown = Shutdown::new()?;
        let (mut watch, config) = Watch::start(file);
        let signal = Arc::clone(&shutdown.requested);
        let (stop, stop_rx) = mpsc::channel();
        let (updates, updates_rx) = mpsc::channel();
        let thread = thread::Builder::new()
            .name("scattershot-config".into())
            .spawn(move || {
                while let Err(mpsc::RecvTimeoutError::Timeout) = stop_rx.recv_timeout(POLL_INTERVAL)
                {
                    let quit = signal.load(Ordering::Relaxed);
                    let update = if quit {
                        Update::Quit
                    } else if let Some(config) = watch.poll() {
                        Update::Reload(config)
                    } else {
                        continue;
                    };
                    if updates.send(update).is_err() {
                        break;
                    }
                    ctx.send_viewport_cmd_to(
                        ViewportId::ROOT,
                        egui::ViewportCommand::RequestPaintWhileHidden,
                    );
                    ctx.request_repaint_of(ViewportId::ROOT);
                    if quit {
                        break;
                    }
                }
            })
            .map_err(|error| format!("cannot start config monitor: {error}"))?;
        Ok((
            Self {
                stop,
                thread: Some(thread),
                _shutdown: shutdown,
            },
            updates_rx,
            config,
        ))
    }
}

impl Drop for Monitor {
    fn drop(&mut self) {
        let _ = self.stop.send(());
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

struct Shutdown {
    requested: Arc<AtomicBool>,
    #[cfg(unix)]
    handlers: Vec<signal_hook::SigId>,
}

#[cfg(unix)]
impl Shutdown {
    fn new() -> Result<Self, String> {
        let mut shutdown = Self {
            requested: Arc::new(AtomicBool::new(false)),
            handlers: Vec::new(),
        };
        for signal in [signal_hook::consts::SIGINT, signal_hook::consts::SIGTERM] {
            let id = signal_hook::flag::register(signal, Arc::clone(&shutdown.requested))
                .map_err(|error| format!("cannot handle shutdown signal: {error}"))?;
            shutdown.handlers.push(id);
        }
        Ok(shutdown)
    }
}

#[cfg(not(unix))]
impl Shutdown {
    fn new() -> Result<Self, String> {
        Ok(Self {
            requested: Arc::new(AtomicBool::new(false)),
        })
    }
}

#[cfg(unix)]
impl Drop for Shutdown {
    fn drop(&mut self) {
        for handler in self.handlers.drain(..) {
            signal_hook::low_level::unregister(handler);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::fs::File;
    use std::io::Write;

    use super::*;
    use crate::config::tests::TempHome;

    #[test]
    fn startup_creates_the_default_template_without_waiting_for_a_reload() {
        let home = TempHome::new("daemon-startup");
        let file = ConfigFile::new(home.0.clone());
        let path = file.path().to_owned();
        let (_, config) = Watch::start(file);

        let generated =
            crate::config::command::run(crate::config::command::Mode::Template).unwrap();
        assert_eq!(fs::read_to_string(path).unwrap(), generated);
        assert!(!config.editor.save.auto);
    }

    #[test]
    fn valid_edits_replace_the_active_config_but_invalid_edits_do_not() {
        let home = std::env::temp_dir().join(format!("scattershot-reload-{}", std::process::id()));
        let _ = fs::remove_dir_all(&home);
        let mut watch = Watch::new(ConfigFile::new(home.clone()));
        let mut active = watch.file.load().unwrap();
        let original = active.capture[0];
        let path = watch.file.path().to_owned();
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        let set_config = |text: &str, revision| {
            let mut file = File::create(&path).unwrap();
            file.write_all(text.as_bytes()).unwrap();
            file.set_modified(SystemTime::UNIX_EPOCH + Duration::from_secs(revision))
                .unwrap();
        };
        set_config("[shortcuts]\ncapture = 'cmd+shift+4'", 1);
        active = watch.poll().unwrap().unwrap();
        let replacement = "cmd+shift+4".parse().unwrap();
        assert_eq!(active.capture, [replacement]);
        assert!(watch.poll().is_none());

        set_config("[shortcuts]\ncapture = false", 2);
        let changed = watch.poll().unwrap();
        assert!(changed.is_err());
        if let Ok(config) = changed {
            active = config;
        }
        assert_eq!(active.capture, [replacement]);
        assert!(watch.poll().is_none());

        fs::remove_file(&path).unwrap();
        assert_eq!(watch.poll().unwrap().unwrap().capture, [original]);
        fs::remove_dir_all(home).unwrap();
    }
}
