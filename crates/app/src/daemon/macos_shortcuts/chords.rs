use global_hotkey::hotkey::{Code, HotKey, Modifiers};
use plist::{Dictionary, Value};

const SHIFT: u64 = 0x0002_0000;

const CONTROL: u64 = 0x0004_0000;

const OPTION: u64 = 0x0008_0000;

const COMMAND: u64 = 0x0010_0000;

const MODIFIER_MASK: u64 = SHIFT | CONTROL | OPTION | COMMAND;

#[derive(Clone, Copy)]
struct Digit {
    ascii: u64,
    virtual_key: u64,
    key: Code,
}

// ANSI keycodes from HIToolbox/Events.h. The first parameter is the
// unshifted digit, as stored by the Screenshots preference pane.
const THREE: Digit = Digit {
    ascii: 51,
    virtual_key: 0x14,
    key: Code::Digit3,
};

const FOUR: Digit = Digit {
    ascii: 52,
    virtual_key: 0x15,
    key: Code::Digit4,
};

const FIVE: Digit = Digit {
    ascii: 53,
    virtual_key: 0x17,
    key: Code::Digit5,
};

#[derive(Clone, Copy)]
pub(super) struct Shortcut {
    pub(super) id: &'static str,
    digit: Digit,
    control: bool,
}

pub(super) const SCREENSHOTS: [Shortcut; 5] = [
    Shortcut {
        id: "28",
        digit: THREE,
        control: false,
    },
    Shortcut {
        id: "29",
        digit: THREE,
        control: true,
    },
    Shortcut {
        id: "30",
        digit: FOUR,
        control: false,
    },
    Shortcut {
        id: "31",
        digit: FOUR,
        control: true,
    },
    Shortcut {
        id: "184",
        digit: FIVE,
        control: false,
    },
];

impl Shortcut {
    fn flags(self) -> u64 {
        COMMAND | SHIFT | if self.control { CONTROL } else { 0 }
    }

    pub(super) fn entry(self) -> Dictionary {
        let value = Dictionary::from_iter([
            ("type", Value::String("standard".into())),
            (
                "parameters",
                Value::Array(vec![
                    self.digit.ascii.into(),
                    self.digit.virtual_key.into(),
                    self.flags().into(),
                ]),
            ),
        ]);
        Dictionary::from_iter([
            ("enabled", Value::Boolean(true)),
            ("value", Value::Dictionary(value)),
        ])
    }

    pub(super) fn collision(
        self,
        entry: Option<&Dictionary>,
        hotkeys: &[HotKey],
    ) -> Option<HotKey> {
        let (virtual_key, flags) = match entry {
            Some(entry) => {
                let value = entry.get("value")?.as_dictionary()?;
                let parameters = value.get("parameters")?.as_array()?;
                (
                    parameters.get(1)?.as_unsigned_integer()?,
                    parameters.get(2)?.as_unsigned_integer()? & MODIFIER_MASK,
                )
            }
            None => (self.digit.virtual_key, self.flags()),
        };
        let digit = [THREE, FOUR, FIVE]
            .into_iter()
            .find(|digit| digit.virtual_key == virtual_key)?;
        let mods = [
            (SHIFT, Modifiers::SHIFT),
            (CONTROL, Modifiers::CONTROL),
            (OPTION, Modifiers::ALT),
            (COMMAND, Modifiers::META),
        ]
        .into_iter()
        .filter_map(|(flag, modifier)| (flags & flag != 0).then_some(modifier))
        .fold(Modifiers::empty(), |mods, modifier| mods | modifier);
        hotkeys
            .iter()
            .copied()
            .find(|key| key.matches(mods, digit.key))
    }
}

pub(super) fn uses_screenshot_digit(hotkeys: &[HotKey]) -> bool {
    hotkeys
        .iter()
        .any(|key| matches!(key.key, Code::Digit3 | Code::Digit4 | Code::Digit5))
}

#[cfg(test)]
#[test]
fn all_five_screenshot_chords_collide_with_their_documented_parameters() {
    for (id, input, triple) in [
        ("28", "cmd+shift+3", [51, 20, 1_179_648]),
        ("29", "ctrl+cmd+shift+3", [51, 20, 1_441_792]),
        ("30", "cmd+shift+4", [52, 21, 1_179_648]),
        ("31", "ctrl+cmd+shift+4", [52, 21, 1_441_792]),
        ("184", "cmd+shift+5", [53, 23, 1_179_648]),
    ] {
        let key = input.parse().unwrap();
        let mut collisions = SCREENSHOTS
            .iter()
            .filter(|entry| entry.collision(None, &[key]).is_some());
        let entry = collisions.next().unwrap();
        assert_eq!(entry.id, id);
        assert!(collisions.next().is_none());
        let Value::Dictionary(value) = &entry.entry()["value"] else {
            panic!("missing value")
        };
        assert_eq!(
            value["parameters"],
            Value::Array(triple.into_iter().map(|n: u64| n.into()).collect())
        );
    }
    let other_modifiers = "alt+cmd+shift+4".parse().unwrap();
    assert!(
        SCREENSHOTS
            .iter()
            .all(|entry| entry.collision(None, &[other_modifiers]).is_none())
    );
}
