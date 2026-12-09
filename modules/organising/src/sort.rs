//! Where a file goes: the user's own rules first, then its type. And the month a
//! screenshot belongs to.

use std::path::{Path, PathBuf};

use handyman_safety::expand_vars;

/// A folder files are sorted into, by type.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Kind {
    /// The id used in settings, such as "images".
    pub id: &'static str,
    /// The folder's name, such as "Images".
    pub folder: &'static str,
    /// File extensions, lowercase and without the dot.
    pub extensions: &'static [&'static str],
}

/// The type folders, in the order the feature list gives them.
pub const KINDS: &[Kind] = &[
    Kind {
        id: "images",
        folder: "Images",
        extensions: &["jpg", "jpeg", "png", "gif", "webp", "heic", "svg"],
    },
    Kind {
        id: "documents",
        folder: "Documents",
        extensions: &["pdf", "doc", "docx", "xls", "xlsx", "ppt", "pptx", "txt", "csv", "md"],
    },
    Kind {
        id: "archives",
        folder: "Archives",
        extensions: &["zip", "rar", "7z", "tar", "gz"],
    },
    Kind {
        id: "installers",
        folder: "Installers",
        extensions: &["exe", "msi", "msix", "apk"],
    },
    Kind {
        id: "videos",
        folder: "Videos",
        extensions: &["mp4", "mkv", "mov", "avi", "webm"],
    },
    Kind {
        id: "audio",
        folder: "Audio",
        extensions: &["mp3", "wav", "m4a", "flac"],
    },
    Kind {
        id: "code",
        folder: "Code",
        extensions: &["json", "js", "ts", "py", "sql", "html", "css"],
    },
];

/// The ids of every kind, for checking settings.
pub fn kind_ids() -> impl Iterator<Item = &'static str> {
    KINDS.iter().map(|kind| kind.id)
}

/// The kind a file name belongs to, from its extension.
pub fn kind_of(name: &str) -> Option<&'static Kind> {
    let ext = Path::new(name).extension()?.to_str()?.to_ascii_lowercase();
    KINDS.iter().find(|kind| kind.extensions.contains(&ext.as_str()))
}

/// One of the user's own rules: a file whose name has `words` in it goes to `folder`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rule {
    pub words: String,
    /// Inside the folder being organised, unless it is a full path.
    pub folder: String,
}

/// Reads rules written one per line as `words = folder`, such as
/// `invoice = Documents\Invoices`. Blank lines are left out.
pub fn parse_rules(lines: &[String]) -> Result<Vec<Rule>, String> {
    let mut rules = Vec::new();
    for line in lines.iter().map(|line| line.trim()).filter(|line| !line.is_empty()) {
        let Some((words, folder)) = line.split_once('=') else {
            return Err(format!(
                "\"{line}\" needs an = between the words and the folder, such as invoice = Documents\\Invoices."
            ));
        };
        let (words, folder) = (words.trim(), folder.trim().trim_end_matches(['\\', '/']));
        if words.is_empty() || folder.is_empty() {
            return Err(format!("\"{line}\" needs words before the = and a folder after it."));
        }
        if folder.split(['\\', '/']).any(|part| part.trim() == "..") {
            return Err(format!("\"{folder}\" can't use .. to go up a folder."));
        }
        rules.push(Rule {
            words: words.to_string(),
            folder: folder.to_string(),
        });
    }
    Ok(rules)
}

/// Where a file goes and how the preview groups it, or `None` to leave it where it is.
/// The first rule whose words are in the name wins; then the file's type, if that kind is
/// picked (none picked means all).
pub fn destination(root: &Path, name: &str, rules: &[Rule], kinds: &[String]) -> Option<(PathBuf, String)> {
    let lower = name.to_lowercase();
    if let Some(rule) = rules.iter().find(|rule| lower.contains(&rule.words.to_lowercase())) {
        let folder = expand_vars(&rule.folder);
        let to = if folder.is_absolute() {
            folder
        } else {
            rule.folder
                .split(['\\', '/'])
                .fold(root.to_path_buf(), |path, part| path.join(part))
        };
        return Some((to, rule.folder.clone()));
    }
    let kind = kind_of(name)?;
    if !kinds.is_empty() && !kinds.iter().any(|id| id == kind.id) {
        return None;
    }
    Some((root.join(kind.folder), kind.folder.to_string()))
}

/// Picture and video types a screenshot tool saves.
const SCREENSHOT_TYPES: &[&str] = &["png", "jpg", "jpeg", "gif", "webp", "bmp", "heic", "mp4"];

pub fn is_screenshot_file(name: &str) -> bool {
    Path::new(name)
        .extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| SCREENSHOT_TYPES.iter().any(|known| ext.eq_ignore_ascii_case(known)))
}

/// The year and month in a file name, such as `Screenshot 2026-12-01 101500.png` or
/// `IMG_20261201_101500.png`. `None` when the name has no date in it.
pub fn month_in_name(name: &str) -> Option<(i16, i8)> {
    let bytes = name.as_bytes();
    let digits = |at: usize, len: usize| -> Option<u32> {
        let part = bytes.get(at..at + len)?;
        part.iter()
            .all(u8::is_ascii_digit)
            .then(|| std::str::from_utf8(part).ok()?.parse().ok())?
    };
    for start in 0..bytes.len() {
        // A date starts where a number starts, not in the middle of one.
        if start > 0 && bytes[start - 1].is_ascii_digit() {
            continue;
        }
        let Some(year) = digits(start, 4) else { continue };
        if !(2000..=2099).contains(&year) {
            continue;
        }
        let month = match bytes.get(start + 4) {
            Some(b'-' | b'_' | b'.') => digits(start + 5, 2),
            Some(byte) if byte.is_ascii_digit() => digits(start + 4, 2),
            _ => None,
        };
        if let Some(month) = month.filter(|month| (1..=12).contains(month)) {
            return Some((year as i16, month as i8));
        }
    }
    None
}

/// A month folder's name, such as `2026-12`.
pub fn month_folder((year, month): (i16, i8)) -> String {
    format!("{year:04}-{month:02}")
}

/// Whether a folder's name is a month folder, such as `2026-12`.
pub fn is_month_folder(name: &str) -> bool {
    name.len() == 7 && name.as_bytes()[4] == b'-' && month_in_name(name).is_some()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn files_go_by_type() {
        assert_eq!(kind_of("photo.JPG").map(|kind| kind.folder), Some("Images"));
        assert_eq!(kind_of("setup.msi").map(|kind| kind.folder), Some("Installers"));
        assert_eq!(kind_of("notes"), None);
        assert_eq!(kind_of("game.sav"), None);
        let root = Path::new("/dl");
        assert_eq!(
            destination(root, "song.mp3", &[], &[]),
            Some((root.join("Audio"), "Audio".to_string()))
        );
        assert_eq!(destination(root, "song.mp3", &[], &["images".into()]), None);
    }

    #[test]
    fn own_rules_come_first() {
        let rules = parse_rules(&["invoice = Documents\\Invoices".into(), "".into(), "  tax=Tax  ".into()]).unwrap();
        assert_eq!(rules.len(), 2);
        let root = Path::new("/dl");
        assert_eq!(
            destination(root, "Invoice-0042.pdf", &rules, &[]),
            Some((
                root.join("Documents").join("Invoices"),
                "Documents\\Invoices".to_string()
            ))
        );
        assert_eq!(
            destination(root, "tax-2026.zip", &rules, &[]),
            Some((root.join("Tax"), "Tax".to_string()))
        );
    }

    #[test]
    fn rules_must_read_clearly() {
        assert!(parse_rules(&["invoice Documents".into()]).is_err());
        assert!(parse_rules(&["= Documents".into()]).is_err());
        assert!(parse_rules(&["invoice =".into()]).is_err());
        assert!(parse_rules(&["invoice = ..\\Elsewhere".into()]).is_err());
    }

    #[test]
    fn months_come_from_names() {
        assert_eq!(month_in_name("Screenshot 2026-12-01 101500.png"), Some((2026, 12)));
        assert_eq!(month_in_name("IMG_20261105_101500.png"), Some((2026, 11)));
        assert_eq!(month_in_name("Screenshot_2025.03.30.png"), Some((2025, 3)));
        assert_eq!(month_in_name("shot 12345678.png"), None);
        assert_eq!(month_in_name("Screenshot (14).png"), None);
        assert_eq!(month_in_name("v19990101.png"), None);
        assert_eq!(month_folder((2026, 3)), "2026-03");
        assert!(is_month_folder("2026-03"));
        assert!(!is_month_folder("2026-13"));
        assert!(!is_month_folder("Holidays"));
    }
}
