use std::process::Command;

use super::*;

struct Scratch {
    domain: String,
    directory: PathBuf,
}

impl Scratch {
    fn new() -> Self {
        let name = format!("com.scattershot.test.{}", std::process::id());
        let directory = std::env::temp_dir().join(&name);
        let _ = fs::remove_dir_all(&directory);
        fs::create_dir(&directory).unwrap();
        Self {
            domain: name,
            directory,
        }
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = Command::new("/usr/bin/defaults")
            .args(["delete", &self.domain])
            .output();
        // `defaults delete` empties the domain but leaves its plist behind.
        if let Some(home) = std::env::var_os("HOME") {
            let plist = PathBuf::from(home)
                .join("Library/Preferences")
                .join(format!("{}.plist", self.domain));
            let _ = fs::remove_file(plist);
        }
        let _ = fs::remove_dir_all(&self.directory);
    }
}

#[test]
fn reload_and_exit_restore_only_our_changes_in_a_scratch_domain() {
    let scratch = Scratch::new();
    let prefs = Defaults::scratch(&scratch.domain);
    let state_path = scratch.directory.join("state.toml");
    let takeover = Takeover { prefs, state_path };
    let mut user_disabled = SCREENSHOTS[1].entry();
    user_disabled.insert("enabled".into(), false.into());
    takeover.prefs.write("29", &user_disabled).unwrap();
    let mut untouched = SCREENSHOTS[4].entry();
    untouched.insert("custom".into(), "keep this value".into());
    takeover.prefs.write("184", &untouched).unwrap();
    let cmd4 = "cmd+shift+4".parse().unwrap();
    let cmd3 = "cmd+shift+3".parse().unwrap();
    let user_key = "ctrl+cmd+shift+3".parse().unwrap();
    let mut activated = 0;
    let mut activate = || {
        activated += 1;
        Ok(())
    };

    takeover
        .reconcile(&[cmd3, cmd4, user_key], true, &mut activate)
        .unwrap();
    let keys = takeover.prefs.read().unwrap();
    assert_eq!(keys.len(), 4);
    assert_eq!(keys["29"].as_dictionary(), Some(&user_disabled));
    assert_eq!(keys["184"].as_dictionary(), Some(&untouched));
    assert!(!enabled(keys["28"].as_dictionary().unwrap()));
    assert!(!enabled(keys["30"].as_dictionary().unwrap()));
    assert_eq!(
        takeover
            .read_state()
            .unwrap()
            .disabled
            .keys()
            .collect::<Vec<_>>(),
        ["28", "30"]
    );

    takeover.reconcile(&[cmd4], true, &mut activate).unwrap();
    let keys = takeover.prefs.read().unwrap();
    assert_eq!(keys["28"].as_dictionary(), Some(&SCREENSHOTS[0].entry()));
    assert!(!enabled(keys["30"].as_dictionary().unwrap()));

    takeover.reconcile(&[], false, &mut activate).unwrap();
    let keys = takeover.prefs.read().unwrap();
    assert_eq!(keys["30"].as_dictionary(), Some(&SCREENSHOTS[2].entry()));
    assert_eq!(keys["29"].as_dictionary(), Some(&user_disabled));
    assert_eq!(keys["184"].as_dictionary(), Some(&untouched));
    assert!(takeover.read_state().unwrap().disabled.is_empty());
    assert_eq!(activated, 3);
}

#[test]
fn a_user_change_to_an_owned_entry_is_not_overwritten_on_exit() {
    let cmd4 = "cmd+shift+4".parse().unwrap();
    let mut entries = Dictionary::new();
    let initial = plan(&State::default(), &entries, &[cmd4], true).unwrap();
    let mut changed = initial.writes[0].1.clone();
    changed.insert("value".into(), SCREENSHOTS[4].entry()["value"].clone());
    entries.insert("30".into(), Value::Dictionary(changed));

    let stop = plan(&initial.final_state, &entries, &[], false).unwrap();
    assert!(stop.writes.is_empty());
    assert!(stop.final_state.disabled.is_empty());
}
