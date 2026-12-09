use std::process::{Command, Output};

use plist::{Dictionary, Value};

const DOMAIN: &str = "com.apple.symbolichotkeys";

const SYMBOLIC_HOTKEYS: &str = "AppleSymbolicHotKeys";

pub(super) struct Defaults<'a> {
    domain: &'a str,
}

impl Defaults<'static> {
    pub(super) fn system() -> Self {
        Self { domain: DOMAIN }
    }
}

impl<'a> Defaults<'a> {
    #[cfg(test)]
    pub(super) fn scratch(domain: &'a str) -> Self {
        Self { domain }
    }

    pub(super) fn read(&self) -> Result<Dictionary, String> {
        let exported = defaults(&["export", self.domain, "-"])?;
        let mut domain: Dictionary = plist::from_bytes(&exported.stdout)
            .map_err(|error| format!("cannot read {}: {error}", self.domain))?;
        match domain.remove(SYMBOLIC_HOTKEYS) {
            Some(Value::Dictionary(keys)) => Ok(keys),
            None => Ok(Dictionary::new()),
            Some(_) => Err(format!("{SYMBOLIC_HOTKEYS} is not a dictionary")),
        }
    }

    pub(super) fn write(&self, id: &str, entry: &Dictionary) -> Result<(), String> {
        let xml = entry_xml(entry)?;
        // Keep all other entries, including ones another app just edited.
        defaults(&[
            "write",
            self.domain,
            SYMBOLIC_HOTKEYS,
            "-dict-add",
            id,
            &xml,
        ])?;
        Ok(())
    }
}

pub(super) fn entry_xml(entry: &Dictionary) -> Result<String, String> {
    let mut xml = Vec::new();
    plist::to_writer_xml(&mut xml, entry).map_err(|error| error.to_string())?;
    String::from_utf8(xml).map_err(|error| error.to_string())
}

fn defaults(args: &[&str]) -> Result<Output, String> {
    let output = Command::new("/usr/bin/defaults")
        .args(args)
        .output()
        .map_err(|error| format!("cannot run defaults: {error}"))?;
    if output.status.success() {
        Ok(output)
    } else {
        Err(format!(
            "defaults {} failed: {}",
            args[0],
            String::from_utf8_lossy(&output.stderr).trim()
        ))
    }
}

pub(super) fn activate() -> Result<(), String> {
    let output = Command::new("/System/Library/PrivateFrameworks/SystemAdministration.framework/Resources/activateSettings")
        .arg("-u")
        .output()
        .map_err(|error| format!("cannot run activateSettings: {error}"))?;
    if output.status.success() {
        Ok(())
    } else {
        Err(format!(
            "activateSettings failed ({}): {}",
            output.status,
            String::from_utf8_lossy(&output.stderr).trim()
        ))
    }
}
