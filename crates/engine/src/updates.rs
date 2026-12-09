//! Checking for a newer Handyman: the latest release on GitHub, compared with this build.
//!
//! Nothing is checked unless the user asks: the Check for updates button, or the daily
//! check they can turn on. Each new version is announced once.

use handyman_store::{Store, Timestamp};
use jiff::SignedDuration;
use serde::{Deserialize, Serialize};

use crate::{Result, general};

/// Where GitHub says which release is the latest.
pub const LATEST_RELEASE: &str = "https://api.github.com/repos/sanjeevnode/handyman/releases/latest";

/// Every release, with its installer. Release pages are under it.
pub const RELEASES_PAGE: &str = "https://github.com/sanjeevnode/handyman/releases";

/// How often the daily check runs.
pub const CHECK_EVERY: SignedDuration = SignedDuration::from_hours(24);

/// When the last check, by the button or the daily one, got an answer.
pub(crate) const CHECKED_AT: &str = "updates.checkedAt";
/// The newest version already announced, so each is announced once.
pub(crate) const TOLD: &str = "updates.told";

/// A release of Handyman.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Release {
    /// Such as "0.2.7".
    pub version: String,
    /// Its page, with the installer to download. Always under [`RELEASES_PAGE`].
    pub page: String,
    pub published_at: Option<Timestamp>,
}

#[derive(Deserialize)]
struct GithubRelease {
    tag_name: String,
    html_url: Option<String>,
    published_at: Option<Timestamp>,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
}

/// Reads GitHub's answer for the latest release.
pub fn latest_release(json: &str) -> std::result::Result<Release, String> {
    let release: GithubRelease =
        serde_json::from_str(json).map_err(|_| "GitHub's answer couldn't be read.".to_owned())?;
    if release.draft || release.prerelease {
        return Err("GitHub's latest release isn't a finished one.".into());
    }
    let version = release.tag_name.trim().trim_start_matches(['v', 'V']).to_owned();
    if parse(&version).is_none() {
        return Err(format!(
            "GitHub's latest release, \"{}\", isn't a version.",
            release.tag_name
        ));
    }
    // The link opens in the browser, so only a page of Handyman's own releases is used.
    let page = release
        .html_url
        .filter(|url| url.starts_with(&format!("{RELEASES_PAGE}/")) && !url.contains(['"', ' ', '\\']))
        .unwrap_or_else(|| RELEASES_PAGE.to_owned());
    Ok(Release {
        version,
        page,
        published_at: release.published_at,
    })
}

/// A version as numbers, and its pre-release text if it has one ("0.3.0-beta.1").
fn parse(version: &str) -> Option<(Vec<u64>, Option<&str>)> {
    let (numbers, pre) = match version.split_once('-') {
        Some((numbers, pre)) => (numbers, Some(pre)),
        None => (version, None),
    };
    let numbers: Vec<u64> = numbers
        .split('.')
        .map(|part| part.parse().ok())
        .collect::<Option<_>>()?;
    (!numbers.is_empty() && numbers.len() <= 4).then_some((numbers, pre))
}

/// Whether `candidate` is a newer version than `current`. A pre-release comes before its
/// release ("0.3.0-beta" is older than "0.3.0"). A version that can't be read is never newer.
pub fn is_newer(candidate: &str, current: &str) -> bool {
    let (Some((new, new_pre)), Some((now, now_pre))) = (parse(candidate), parse(current)) else {
        return false;
    };
    let width = new.len().max(now.len());
    let padded = |numbers: &[u64]| -> Vec<u64> { (0..width).map(|at| numbers.get(at).copied().unwrap_or(0)).collect() };
    match padded(&new).cmp(&padded(&now)) {
        std::cmp::Ordering::Greater => true,
        std::cmp::Ordering::Less => false,
        std::cmp::Ordering::Equal => match (new_pre, now_pre) {
            (None, Some(_)) => true,
            (Some(new), Some(now)) => new > now,
            _ => false,
        },
    }
}

/// When the last check got an answer.
pub fn last_checked(store: &Store) -> Result<Option<Timestamp>> {
    Ok(store.setting(CHECKED_AT)?.and_then(|text| text.parse().ok()))
}

/// Records that a check got an answer.
pub fn checked(store: &Store, at: Timestamp) -> Result<()> {
    Ok(store.set_setting(CHECKED_AT, &at.to_string())?)
}

/// Whether the daily check is on and a day has passed since the last answer.
pub fn daily_check_due(store: &Store, now: Timestamp) -> Result<bool> {
    if !general(store)?.check_for_updates {
        return Ok(false);
    }
    Ok(match last_checked(store)? {
        Some(at) => now.duration_since(at) >= CHECK_EVERY || at > now,
        None => true,
    })
}

/// Whether `version` should be announced: it hasn't been yet. Records that it has.
pub fn announce_once(store: &Store, version: &str) -> Result<bool> {
    let told = store.setting(TOLD)?;
    if told.as_deref().is_some_and(|told| !is_newer(version, told)) {
        return Ok(false);
    }
    store.set_setting(TOLD, version)?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{General, set_general};

    fn at(text: &str) -> Timestamp {
        text.parse().unwrap()
    }

    #[test]
    fn reads_githubs_latest_release() {
        let json = r#"{
            "tag_name": "v0.2.7",
            "html_url": "https://github.com/sanjeevnode/handyman/releases/tag/v0.2.7",
            "published_at": "2026-12-10T08:00:00Z",
            "draft": false,
            "prerelease": false,
            "assets": []
        }"#;
        let release = latest_release(json).unwrap();
        assert_eq!(release.version, "0.2.7");
        assert_eq!(
            release.page,
            "https://github.com/sanjeevnode/handyman/releases/tag/v0.2.7"
        );
        assert_eq!(release.published_at, Some(at("2026-12-10T08:00:00Z")));
    }

    #[test]
    fn a_link_elsewhere_becomes_the_releases_page() {
        for url in [
            "https://example.com/handyman.exe",
            "https://github.com/sanjeevnode/handyman/releases.evil.com/x",
            "https://github.com/sanjeevnode/handyman/releases/tag/v1\" onclick",
        ] {
            let json = serde_json::json!({ "tag_name": "v0.3.0", "html_url": url }).to_string();
            assert_eq!(latest_release(&json).unwrap().page, RELEASES_PAGE, "{url}");
        }
    }

    #[test]
    fn unfinished_or_odd_releases_are_not_offered() {
        assert!(latest_release(r#"{"tag_name": "v0.3.0", "prerelease": true}"#).is_err());
        assert!(latest_release(r#"{"tag_name": "v0.3.0", "draft": true}"#).is_err());
        assert!(latest_release(r#"{"tag_name": "nightly"}"#).is_err());
        assert!(latest_release("<html>").is_err());
    }

    #[test]
    fn compares_versions() {
        assert!(is_newer("0.2.10", "0.2.9"));
        assert!(is_newer("1.0.0", "0.9.9"));
        assert!(is_newer("0.3", "0.2.9"));
        assert!(is_newer("0.3.0", "0.3.0-beta.1"));
        assert!(is_newer("0.3.0-beta.2", "0.3.0-beta.1"));
        assert!(!is_newer("0.2.6", "0.2.6"));
        assert!(!is_newer("0.2.6", "0.2.7"));
        assert!(!is_newer("0.3.0-beta", "0.3.0"));
        assert!(!is_newer("0.2.6.0", "0.2.6"));
        assert!(!is_newer("next", "0.2.6"));
    }

    #[test]
    fn the_daily_check_is_off_unless_turned_on() {
        let store = Store::open_in_memory().unwrap();
        let now = at("2026-12-09T09:00:00Z");
        assert!(!daily_check_due(&store, now).unwrap());

        set_general(
            &store,
            General {
                check_for_updates: true,
                ..General::default()
            },
        )
        .unwrap();
        assert!(daily_check_due(&store, now).unwrap());
        checked(&store, now).unwrap();
        assert_eq!(last_checked(&store).unwrap(), Some(now));
        assert!(!daily_check_due(&store, at("2026-12-10T08:59:00Z")).unwrap());
        assert!(daily_check_due(&store, at("2026-12-10T09:00:00Z")).unwrap());
        // A clock put back doesn't stop the checks for good.
        assert!(daily_check_due(&store, at("2026-12-01T09:00:00Z")).unwrap());
    }

    #[test]
    fn each_version_is_announced_once() {
        let store = Store::open_in_memory().unwrap();
        assert!(announce_once(&store, "0.2.7").unwrap());
        assert!(!announce_once(&store, "0.2.7").unwrap());
        assert!(!announce_once(&store, "0.2.6").unwrap());
        assert!(announce_once(&store, "0.2.8").unwrap());
    }
}
