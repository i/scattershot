//! Running as Scattershot.app. LaunchServices starts the bundle without
//! arguments (from Finder, Spotlight, the Homebrew cask's install step or the
//! login item), and that launch runs the daemon in the background.

use std::fs::{self, OpenOptions};
use std::io;
use std::os::fd::AsRawFd;

use objc2_service_management::{SMAppService, SMAppServiceStatus};

const BUNDLE_ID: &str = "sh.scattershot";

/// The log a launched app writes, since it has no terminal.
const LOG: &str = "Library/Logs/Scattershot.log";

pub fn launched_as_app() -> bool {
    // LaunchServices puts the launched app's ID in this variable. A shell
    // inherits its terminal's ID instead, so running `scattershot` there with
    // no arguments still prints help.
    std::env::args_os().len() == 1
        && std::env::var_os("__CFBundleIdentifier").is_some_and(|id| id == BUNDLE_ID)
}

/// Gives the daemon what a terminal or `brew services` used to: a place for
/// its messages, and a start at every login.
pub fn prepare() {
    // Without the log the messages are lost, which is no worse than before.
    let _ = redirect_output();
    start_at_login();
}

fn redirect_output() -> io::Result<()> {
    let home = std::env::home_dir().ok_or(io::ErrorKind::NotFound)?;
    let path = home.join(LOG);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let log = OpenOptions::new().create(true).append(true).open(path)?;
    for target in [libc::STDOUT_FILENO, libc::STDERR_FILENO] {
        if duplicate(log.as_raw_fd(), target) == -1 {
            return Err(io::Error::last_os_error());
        }
    }
    Ok(())
}

#[expect(
    unsafe_code,
    reason = "std has no safe way to replace stdout and stderr"
)]
fn duplicate(source: libc::c_int, target: libc::c_int) -> libc::c_int {
    // SAFETY: both are open descriptors; dup2 only repoints `target`.
    unsafe { libc::dup2(source, target) }
}

#[expect(unsafe_code, reason = "ServiceManagement calls are bound as unsafe")]
fn start_at_login() {
    // SAFETY: these calls take no arguments beyond the service itself.
    let service = unsafe { SMAppService::mainAppService() };
    // Only a fresh install registers, so a login item the user switched off
    // in System Settings stays off.
    if unsafe { service.status() } != SMAppServiceStatus::NotRegistered {
        return;
    }
    if let Err(error) = unsafe { service.registerAndReturnError() } {
        eprintln!(
            "scattershot: cannot start at login: {}",
            error.localizedDescription()
        );
    }
}
