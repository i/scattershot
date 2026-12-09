mod chords;
mod defaults;

#[cfg(test)]
mod tests;

use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use global_hotkey::hotkey::HotKey;
use plist::{Dictionary, Value};
use serde::{Deserialize, Serialize};

use self::chords::{SCREENSHOTS, uses_screenshot_digit};
use self::defaults::{Defaults, entry_xml};

pub(super) struct Takeover<'a> {
    prefs: Defaults<'a>,
    state_path: PathBuf,
}

impl Takeover<'static> {
    pub(super) fn new(config_path: &Path) -> Self {
        Self {
            prefs: Defaults::system(),
            state_path: config_path.with_file_name("state.toml"),
        }
    }

    pub(super) fn update(
        &self,
        hotkeys: &[HotKey],
        take_over: bool,
    ) -> Result<Vec<HotKey>, String> {
        self.reconcile(hotkeys, take_over, defaults::activate)
    }
}

impl Takeover<'_> {
    fn reconcile(
        &self,
        hotkeys: &[HotKey],
        take_over: bool,
        activate: impl FnOnce() -> Result<(), String>,
    ) -> Result<Vec<HotKey>, String> {
        let state = self.read_state()?;
        if state.disabled.is_empty() && !uses_screenshot_digit(hotkeys) {
            return Ok(Vec::new());
        }
        let plan = plan(&state, &self.prefs.read()?, hotkeys, take_over)?;
        // Save ownership before any write so a killed daemon can be recovered on restart.
        if plan.pending_state != state {
            self.write_state(&plan.pending_state)?;
        }
        if !plan.writes.is_empty() {
            let writes = plan
                .writes
                .iter()
                .try_for_each(|(id, entry)| self.prefs.write(id, entry));
            let applied = activate();
            writes?;
            applied?;
        }
        if plan.final_state != plan.pending_state {
            self.write_state(&plan.final_state)?;
        }
        Ok(plan.blocked)
    }

    fn read_state(&self) -> Result<State, String> {
        match fs::read_to_string(&self.state_path) {
            Ok(text) => toml::from_str(&text).map_err(|error| self.state_error(error.message())),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(State::default()),
            Err(error) => Err(self.state_error(error)),
        }
    }

    fn write_state(&self, state: &State) -> Result<(), String> {
        let data = toml::to_string(state).map_err(|error| self.state_error(error))?;
        let temporary = self
            .state_path
            .with_extension(format!("toml.{}.tmp", std::process::id()));
        fs::create_dir_all(self.state_path.parent().expect("config has a parent"))
            .and_then(|()| fs::write(&temporary, data))
            .and_then(|()| fs::rename(&temporary, &self.state_path))
            .map_err(|error| {
                let _ = fs::remove_file(&temporary);
                self.state_error(error)
            })
    }

    fn state_error(&self, error: impl std::fmt::Display) -> String {
        format!("{}: {error}", self.state_path.display())
    }
}

#[derive(Clone, Default, Deserialize, PartialEq, Eq, Serialize)]
#[serde(deny_unknown_fields)]
struct State {
    // Store the original entry losslessly, including any extra preference fields.
    disabled: BTreeMap<String, String>,
}

struct Plan {
    pending_state: State,
    final_state: State,
    writes: Vec<(&'static str, Dictionary)>,
    blocked: Vec<HotKey>,
}

fn plan(
    state: &State,
    entries: &Dictionary,
    hotkeys: &[HotKey],
    take_over: bool,
) -> Result<Plan, String> {
    let mut plan = Plan {
        pending_state: state.clone(),
        final_state: state.clone(),
        writes: Vec::new(),
        blocked: Vec::new(),
    };
    for shortcut in SCREENSHOTS {
        let id = shortcut.id;
        let current = entries
            .get(id)
            .map(|value| {
                value
                    .as_dictionary()
                    .ok_or_else(|| format!("macOS screenshot shortcut {id} is not a dictionary"))
            })
            .transpose()?;
        let collision = shortcut.collision(current, hotkeys);
        if let Some(xml) = state.disabled.get(id) {
            let original: Dictionary = plist::from_bytes(xml.as_bytes()).map_err(|error| {
                format!("cannot restore macOS screenshot shortcut {id}: {error}")
            })?;
            let mut our_disabled_entry = original.clone();
            our_disabled_entry.insert("enabled".into(), false.into());
            if current == Some(&our_disabled_entry) {
                if take_over && collision.is_some() {
                    continue;
                }
                plan.writes.push((id, original));
                plan.final_state.disabled.remove(id);
                plan.blocked.extend(collision);
                continue;
            }
            // An external edit wins over our record of what was disabled.
            plan.final_state.disabled.remove(id);
        }
        if let Some(hotkey) = collision.filter(|_| current.is_none_or(enabled)) {
            if take_over {
                let mut original = current.cloned().unwrap_or_else(|| shortcut.entry());
                let xml = entry_xml(&original)?;
                plan.pending_state.disabled.insert(id.into(), xml.clone());
                plan.final_state.disabled.insert(id.into(), xml);
                original.insert("enabled".into(), false.into());
                plan.writes.push((id, original));
            } else {
                plan.blocked.push(hotkey);
            }
        }
    }
    plan.blocked.dedup();
    Ok(plan)
}

fn enabled(entry: &Dictionary) -> bool {
    match entry.get("enabled") {
        Some(Value::Boolean(enabled)) => *enabled,
        Some(Value::Integer(enabled)) => enabled.as_signed().is_some_and(|number| number != 0),
        None => true,
        Some(_) => false,
    }
}
