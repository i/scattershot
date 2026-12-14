//! Linux clipboard: a hidden helper process owns the selection after the editor exits.
//!
//! The editor encodes the PNG once and streams it to `scattershot serve-clipboard` over a
//! pipe. The helper claims the clipboard (Wayland data-control or X11 selection ownership),
//! acknowledges on stdout, then keeps serving pastes until another client takes ownership.

mod wayland;
mod x11;

use std::io::{self, BufRead, BufReader, Read, Write};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use scattershot_render::Pixmap;

use super::ClipboardError;
use crate::capture::linux::is_wayland;
use crate::export;

pub const COMMAND: &str = "serve-clipboard";

const ACK_TIMEOUT: Duration = Duration::from_secs(10);
const MAX_SECTION: u64 = 1 << 32;

impl<E: std::error::Error> From<E> for ClipboardError {
    fn from(error: E) -> Self {
        Self(error.to_string())
    }
}

/// Everything a paste can ask for, shared between the editor and its helper.
struct Payload {
    png: Vec<u8>,
    text: String,
}

impl Payload {
    fn write_to(&self, mut output: impl Write) -> io::Result<()> {
        output.write_all(&(self.png.len() as u64).to_le_bytes())?;
        output.write_all(&(self.text.len() as u64).to_le_bytes())?;
        output.write_all(&self.png)?;
        output.write_all(self.text.as_bytes())?;
        output.flush()
    }

    fn read_from(mut input: impl Read) -> Result<Self, ClipboardError> {
        let png_len = read_len(&mut input)?;
        let text_len = read_len(&mut input)?;
        let png = read_section(&mut input, png_len)?;
        let text = String::from_utf8(read_section(&mut input, text_len)?)
            .map_err(|_| ClipboardError("the clipboard text was not UTF-8".into()))?;
        Ok(Self { png, text })
    }
}

fn read_len(input: &mut impl Read) -> Result<u64, ClipboardError> {
    let mut bytes = [0; 8];
    input.read_exact(&mut bytes)?;
    let len = u64::from_le_bytes(bytes);
    if len >= MAX_SECTION {
        return Err(ClipboardError("the clipboard payload is too large".into()));
    }
    Ok(len)
}

fn read_section(input: &mut impl Read, len: u64) -> Result<Vec<u8>, ClipboardError> {
    let mut bytes = Vec::new();
    input.take(len).read_to_end(&mut bytes)?;
    if bytes.len() as u64 != len {
        return Err(ClipboardError("the clipboard payload was truncated".into()));
    }
    Ok(bytes)
}

pub struct SystemClipboard {
    program: PathBuf,
}

impl SystemClipboard {
    pub fn new() -> Result<Self, ClipboardError> {
        let program = std::env::current_exe()
            .map_err(|error| ClipboardError(format!("could not locate Scattershot: {error}")))?;
        Ok(Self { program })
    }

    pub fn copy(&mut self, annotated: &Pixmap, prompt: &str) -> Result<(), ClipboardError> {
        let mut png = Vec::new();
        export::write_png(&mut png, annotated, prompt).map_err(|error| {
            ClipboardError(format!("could not encode the annotated PNG: {error}"))
        })?;
        let payload = Payload {
            png,
            text: prompt.to_owned(),
        };
        let mut helper = Command::new(&self.program);
        helper.arg(COMMAND);
        run_helper(helper, payload, ACK_TIMEOUT)
    }
}

/// Starts the detached helper and returns once it has published the clipboard.
fn run_helper(
    mut command: Command,
    payload: Payload,
    timeout: Duration,
) -> Result<(), ClipboardError> {
    use std::os::unix::process::CommandExt;

    let mut child = command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        // Outlive the editor and its terminal's process group.
        .process_group(0)
        .spawn()
        .map_err(|error| {
            ClipboardError(format!("could not start the clipboard helper: {error}"))
        })?;
    let stdin = child.stdin.take();
    let stdout = child.stdout.take();
    let (Some(mut stdin), Some(stdout)) = (stdin, stdout) else {
        stop(child);
        return Err(ClipboardError("the clipboard helper has no pipes".into()));
    };

    let (sender, receiver) = mpsc::channel();
    thread::spawn(move || {
        let written = payload.write_to(&mut stdin);
        drop(stdin);
        let mut line = String::new();
        let read = BufReader::new(stdout).read_line(&mut line);
        let _ = sender.send((written, read.map(|_| line)));
    });

    let result = match receiver.recv_timeout(timeout) {
        Ok((written, Ok(line))) => parse_ack(&line, written),
        Ok((_, Err(error))) => Err(ClipboardError(format!(
            "could not read the clipboard helper reply: {error}"
        ))),
        Err(_) => Err(ClipboardError(
            "the clipboard helper did not respond in time".into(),
        )),
    };
    match result {
        Ok(()) => {
            // The helper now serves pastes on its own; just collect its exit status later.
            thread::spawn(move || {
                let _ = child.wait();
            });
            Ok(())
        }
        Err(error) => {
            stop(child);
            Err(error)
        }
    }
}

fn parse_ack(line: &str, written: io::Result<()>) -> Result<(), ClipboardError> {
    let line = line.trim_end();
    if line == "OK" {
        return Ok(());
    }
    if let Some(message) = line.strip_prefix("ERR ") {
        return Err(ClipboardError(message.to_owned()));
    }
    Err(ClipboardError(match written {
        Err(error) => format!("the clipboard helper exited early: {error}"),
        Ok(()) => "the clipboard helper exited without publishing".into(),
    }))
}

fn stop(mut child: Child) {
    let _ = child.kill();
    let _ = child.wait();
}

/// Runs the hidden `serve-clipboard` helper until another client takes the clipboard.
pub fn serve() -> Result<(), ClipboardError> {
    let payload = Payload::read_from(io::stdin().lock())?;
    if is_wayland() {
        acknowledge_and_serve(wayland::publish(payload), wayland::Serving::run)
    } else {
        acknowledge_and_serve(x11::publish(payload), x11::Serving::run)
    }
}

fn acknowledge_and_serve<T>(
    published: Result<T, ClipboardError>,
    run: impl FnOnce(T) -> Result<(), ClipboardError>,
) -> Result<(), ClipboardError> {
    let mut stdout = io::stdout().lock();
    match published {
        Ok(serving) => {
            let _ = writeln!(stdout, "OK").and_then(|()| stdout.flush());
            drop(stdout);
            run(serving)
        }
        Err(error) => {
            let message = error.to_string().replace('\n', " ");
            let _ = writeln!(stdout, "ERR {message}").and_then(|()| stdout.flush());
            Err(error)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn payload() -> Payload {
        Payload {
            png: vec![0x89, b'P', b'N', b'G', 0, 1, 2],
            text: "fix the überbutton".into(),
        }
    }

    fn shell(script: &str) -> Command {
        let mut command = Command::new("sh");
        command.args(["-c", script]);
        command
    }

    #[test]
    fn payload_round_trips() {
        let mut bytes = Vec::new();
        payload().write_to(&mut bytes).unwrap();
        let decoded = Payload::read_from(bytes.as_slice()).unwrap();
        assert_eq!(decoded.png, payload().png);
        assert_eq!(decoded.text, payload().text);
    }

    #[test]
    fn truncated_payload_is_rejected() {
        let mut bytes = Vec::new();
        payload().write_to(&mut bytes).unwrap();
        bytes.pop();
        assert!(Payload::read_from(bytes.as_slice()).is_err());
    }

    #[test]
    fn oversized_payload_is_rejected_before_allocating() {
        let mut bytes = u64::MAX.to_le_bytes().to_vec();
        bytes.extend_from_slice(&0u64.to_le_bytes());
        assert!(Payload::read_from(bytes.as_slice()).is_err());
    }

    #[test]
    fn helper_ack_completes_the_copy() {
        let helper = shell("cat >/dev/null; echo OK; sleep 0.2");
        run_helper(helper, payload(), Duration::from_secs(5)).unwrap();
    }

    #[test]
    fn helper_failure_is_reported() {
        let helper = shell("cat >/dev/null; echo 'ERR no data-control'");
        let error = run_helper(helper, payload(), Duration::from_secs(5)).unwrap_err();
        assert_eq!(error.to_string(), "no data-control");
    }

    #[test]
    fn helper_exit_without_ack_is_an_error() {
        let helper = shell("exit 3");
        assert!(run_helper(helper, payload(), Duration::from_secs(5)).is_err());
    }

    #[test]
    fn silent_helper_times_out_and_is_stopped() {
        let helper = shell("exec sleep 30");
        let error = run_helper(helper, payload(), Duration::from_millis(200)).unwrap_err();
        assert!(error.to_string().contains("in time"));
    }
}
