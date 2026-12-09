//! Which files are screenshots that still have the name their tool gave them.

/// Picture endings screenshot tools save as.
const PICTURES: &[&str] = &["png", "jpg", "jpeg", "gif", "bmp", "webp"];

/// Whether a file name looks like one a screenshot tool gave, and so can go when it is
/// old. A screenshot the user renamed was probably kept on purpose, so it stays.
///
/// Recognised names:
/// - Windows 11 Snipping Tool and Win + PrtScn: `Screenshot 2026-12-09 101500.png`
/// - Windows 10 Win + PrtScn: `Screenshot (12).png`
/// - macOS: `Screenshot 2026-12-09 at 10.15.00.png`
/// - Android: `Screenshot_20261209-101500_Chrome.jpg`
///
/// Each may end with a copy number such as ` (2)`. In folders the user adds, ShareX's
/// names count too: see [`looks_like_a_capture`].
pub fn looks_like_a_screenshot(name: &str) -> bool {
    let lower = name.to_lowercase();
    let Some((stem, ending)) = lower.rsplit_once('.') else {
        return false;
    };
    if !PICTURES.contains(&ending) {
        return false;
    }
    let stem = without_copy_number(stem);
    stem.strip_prefix("screenshot").is_some_and(|rest| {
        rest.is_empty()
            || shaped(rest, " 9999-99-99 999999")
            || shaped(rest, " 9999-99-99 at 99.99.99")
            || android(rest)
    })
}

/// [`looks_like_a_screenshot`], or ShareX's default name: the app's name, then ten random
/// letters and digits, as in `firefox_Ab3dE5gH7j.png`. Only for folders the user added,
/// such as ShareX's own, because ordinary names can look like that too.
pub fn looks_like_a_capture(name: &str) -> bool {
    if looks_like_a_screenshot(name) {
        return true;
    }
    match name.rsplit_once('.') {
        Some((stem, ending)) => PICTURES.contains(&ending.to_lowercase().as_str()) && sharex(without_copy_number(stem)),
        None => false,
    }
}

/// `name (2)` → `name`.
fn without_copy_number(stem: &str) -> &str {
    if let Some(open) = stem.rfind(" (")
        && let Some(number) = stem[open + 2..].strip_suffix(')')
        && !number.is_empty()
        && number.bytes().all(|b| b.is_ascii_digit())
    {
        return &stem[..open];
    }
    stem
}

/// Whether `text` has the shape of `pattern`, where `9` stands for any digit.
fn shaped(text: &str, pattern: &str) -> bool {
    text.len() == pattern.len()
        && text
            .bytes()
            .zip(pattern.bytes())
            .all(|(t, p)| if p == b'9' { t.is_ascii_digit() } else { t == p })
}

/// `_20261209-101500` or `_20261209_101500`, maybe followed by `_AppName`.
fn android(rest: &str) -> bool {
    let stamp = rest.get(..16).unwrap_or("");
    let after = rest.get(16..).unwrap_or("");
    (shaped(stamp, "_99999999-999999") || shaped(stamp, "_99999999_999999"))
        && (after.is_empty() || after.starts_with('_'))
}

/// ShareX names files after the app, then ten random letters and digits: `chrome_Ab3dE5gH7j`.
/// The random part mixes capitals, small letters and digits, which ordinary names rarely
/// do, so all three must be there. A ShareX name that happens to lack one stays, which is
/// the safe way to be wrong.
fn sharex(stem: &str) -> bool {
    let Some((app, random)) = stem.rsplit_once('_') else {
        return false;
    };
    !app.is_empty()
        && !app.contains(' ')
        && random.len() == 10
        && random.bytes().all(|b| b.is_ascii_alphanumeric())
        && random.bytes().any(|b| b.is_ascii_digit())
        && random.bytes().any(|b| b.is_ascii_uppercase())
        && random.bytes().any(|b| b.is_ascii_lowercase())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn screenshot_tool_names_can_go() {
        for name in [
            "Screenshot 2026-12-09 101500.png",
            "Screenshot 2026-12-09 101500 (2).png",
            "Screenshot (12).png",
            "Screenshot.png",
            "screenshot 2026-12-09 at 10.15.00.PNG",
            "Screenshot_20261209-101500_Chrome.jpg",
            "Screenshot_20261209_101500.jpg",
        ] {
            assert!(looks_like_a_screenshot(name), "{name}");
            assert!(looks_like_a_capture(name), "{name}");
        }
    }

    #[test]
    fn sharex_names_count_only_in_added_folders() {
        for name in ["firefox_Ab3dE5gH7j.png", "Code_x9YzQ2wE1r (2).jpg"] {
            assert!(!looks_like_a_screenshot(name), "{name}");
            assert!(looks_like_a_capture(name), "{name}");
        }
        for name in [
            "report_ABCDEFGHIJ.png",
            "holiday_photos.png",
            "my_screenshot.png",
            "firefox_Ab3dE5gH7j.txt",
        ] {
            assert!(!looks_like_a_capture(name), "{name}");
        }
    }

    #[test]
    fn renamed_screenshots_and_other_files_stay() {
        for name in [
            "Bug report - login page.png",
            "Screenshot of the invoice.png",
            "Screenshot 2026-12-09 101500.txt",
            "Screenshot 2026-12-09 101500.mp4",
            "holiday_photos.png",
            "my_screenshot.png",
            "Screenshot",
            "report_ABCDEFGHIJ.png",
        ] {
            assert!(!looks_like_a_screenshot(name), "{name}");
        }
    }
}
