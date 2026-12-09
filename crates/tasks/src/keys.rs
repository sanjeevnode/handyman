//! Keyboard shortcuts as people write them, such as "Ctrl+Alt+1" or "Win+Ctrl+Alt+C".

use std::fmt;

/// A shortcut: some of Win, Ctrl, Alt and Shift, and one key.
///
/// It reads modifiers in any order and any case ("alt+ctrl+k"), and writes them in one
/// order ("Ctrl+Alt+K"), so two ways of writing the same keys compare equal.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Keys {
    pub win: bool,
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    /// The key as Handyman writes it: "K", "1", "F5", "Space", "PageUp", "-".
    pub key: String,
}

/// Keys that can end a shortcut, besides letters, digits and F1 to F24, with the names
/// people may type for them. The first name is how Handyman writes it.
const NAMED: &[&[&str]] = &[
    &["Space"],
    &["Enter", "Return"],
    &["Tab"],
    &["Backspace"],
    &["Delete", "Del"],
    &["Insert", "Ins"],
    &["Home"],
    &["End"],
    &["PageUp", "PgUp"],
    &["PageDown", "PgDn"],
    &["Up", "ArrowUp"],
    &["Down", "ArrowDown"],
    &["Left", "ArrowLeft"],
    &["Right", "ArrowRight"],
    &["Escape", "Esc"],
    &["Pause"],
    &["PrintScreen", "PrtSc"],
    &["-", "Minus"],
    &["=", "Equal"],
    &["[", "BracketLeft"],
    &["]", "BracketRight"],
    &[";", "Semicolon"],
    &["'", "Quote"],
    &[",", "Comma"],
    &[".", "Period"],
    &["/", "Slash"],
    &["\\", "Backslash"],
    &["`", "Backquote"],
];

impl Keys {
    /// Reads a shortcut such as "Ctrl+Alt+1". It needs Ctrl, Alt or Win, so it never gets
    /// in the way of typing, and exactly one other key.
    pub fn parse(text: &str) -> Result<Keys, String> {
        let text = text.trim();
        if text.is_empty() {
            return Err("Press the keys for the shortcut, such as Ctrl+Alt+1.".into());
        }
        let mut keys = Keys {
            win: false,
            ctrl: false,
            alt: false,
            shift: false,
            key: String::new(),
        };
        let parts: Vec<&str> = text.split('+').map(str::trim).collect();
        let (last, modifiers) = parts.split_last().expect("split always gives one part");
        for part in modifiers {
            match part.to_ascii_lowercase().as_str() {
                "win" | "windows" | "super" | "meta" => keys.win = true,
                "ctrl" | "control" => keys.ctrl = true,
                "alt" => keys.alt = true,
                "shift" => keys.shift = true,
                "" => return Err(format!("\"{text}\" has a + with nothing after it.")),
                other => {
                    return Err(format!(
                        "\"{other}\" isn't Ctrl, Alt, Shift or Win. A shortcut has one key at the end, such as Ctrl+Alt+1."
                    ));
                }
            }
        }
        keys.key = key_name(last).ok_or_else(|| {
            if is_modifier(last) {
                format!("\"{text}\" needs a key after the modifiers, such as Ctrl+Alt+1.")
            } else {
                format!("Handyman can't use \"{last}\" in a shortcut. Use a letter, a number or F1 to F24.")
            }
        })?;
        if !(keys.ctrl || keys.alt || keys.win) {
            return Err(format!(
                "{keys} would get in the way of typing. Add Ctrl, Alt or Win, such as Ctrl+Alt+{}.",
                keys.key
            ));
        }
        if keys.ctrl && keys.alt && matches!(keys.key.as_str(), "Delete") {
            return Err("Windows keeps Ctrl+Alt+Delete for itself. Pick other keys.".into());
        }
        Ok(keys)
    }

    /// The same shortcut written for the global-hotkey library, which says Super for Win.
    pub fn hotkey_text(&self) -> String {
        let mut parts: Vec<&str> = Vec::new();
        if self.win {
            parts.push("Super");
        }
        if self.ctrl {
            parts.push("Ctrl");
        }
        if self.alt {
            parts.push("Alt");
        }
        if self.shift {
            parts.push("Shift");
        }
        let key = match self.key.as_str() {
            "Up" => "ArrowUp",
            "Down" => "ArrowDown",
            "Left" => "ArrowLeft",
            "Right" => "ArrowRight",
            key => key,
        };
        parts.push(key);
        parts.join("+")
    }
}

impl fmt::Display for Keys {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (on, name) in [
            (self.win, "Win"),
            (self.ctrl, "Ctrl"),
            (self.alt, "Alt"),
            (self.shift, "Shift"),
        ] {
            if on {
                write!(f, "{name}+")?;
            }
        }
        f.write_str(&self.key)
    }
}

fn is_modifier(text: &str) -> bool {
    matches!(
        text.to_ascii_lowercase().as_str(),
        "win" | "windows" | "super" | "meta" | "ctrl" | "control" | "alt" | "shift"
    )
}

/// The key as Handyman writes it, or `None` if it can't end a shortcut.
fn key_name(text: &str) -> Option<String> {
    let upper = text.to_ascii_uppercase();
    if upper.len() == 1 && upper.bytes().all(|b| b.is_ascii_alphanumeric()) {
        return Some(upper);
    }
    if let Some(number) = upper.strip_prefix('F')
        && number.parse::<u8>().is_ok_and(|n| (1..=24).contains(&n))
        && !number.starts_with('0')
    {
        return Some(upper);
    }
    NAMED
        .iter()
        .find(|names| names.iter().any(|name| name.eq_ignore_ascii_case(text)))
        .map(|names| names[0].to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn written(text: &str) -> String {
        Keys::parse(text).unwrap().to_string()
    }

    #[test]
    fn any_order_and_case_reads_the_same() {
        assert_eq!(written("ctrl+alt+1"), "Ctrl+Alt+1");
        assert_eq!(written("Alt + Ctrl + k"), "Ctrl+Alt+K");
        assert_eq!(written("Ctrl+Alt+Win+c"), "Win+Ctrl+Alt+C");
        assert_eq!(written("ctrl+shift+f5"), "Ctrl+Shift+F5");
        assert_eq!(written("Ctrl+Alt+pgup"), "Ctrl+Alt+PageUp");
        assert_eq!(written("Ctrl+Alt+minus"), "Ctrl+Alt+-");
        assert_eq!(Keys::parse("Ctrl+Alt+K"), Keys::parse("alt+ctrl+k"));
    }

    #[test]
    fn it_needs_ctrl_alt_or_win() {
        assert!(Keys::parse("K").unwrap_err().contains("in the way of typing"));
        assert!(Keys::parse("Shift+K").is_err());
        assert!(Keys::parse("Alt+F4").is_ok());
        assert!(Keys::parse("Win+F9").is_ok());
    }

    #[test]
    fn it_needs_exactly_one_key() {
        assert!(Keys::parse("").is_err());
        assert!(Keys::parse("Ctrl+Alt").unwrap_err().contains("needs a key"));
        assert!(Keys::parse("Ctrl+K+L").unwrap_err().contains("isn't Ctrl"));
        assert!(Keys::parse("Ctrl++").is_err());
        assert!(Keys::parse("Ctrl+F25").is_err());
        assert!(Keys::parse("Ctrl+F0").is_err());
        assert!(Keys::parse("Ctrl+Alt+Delete").unwrap_err().contains("Windows keeps"));
    }

    #[test]
    fn written_for_the_hotkey_library() {
        assert_eq!(Keys::parse("Win+Ctrl+Alt+S").unwrap().hotkey_text(), "Super+Ctrl+Alt+S");
        assert_eq!(Keys::parse("Ctrl+Alt+Up").unwrap().hotkey_text(), "Ctrl+Alt+ArrowUp");
        assert_eq!(Keys::parse("Ctrl+Alt+-").unwrap().hotkey_text(), "Ctrl+Alt+-");
    }
}
