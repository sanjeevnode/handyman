//! Checking for a newer Handyman: the Check for updates button in Settings, and the daily
//! check if the user turned it on. Only GitHub's note about the latest release is read;
//! the installer is downloaded from its page in the browser, by the user.

use std::io::ErrorKind;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use handyman_engine::{
    LATEST_RELEASE, RELEASES_PAGE, Release, announce_once, checked, daily_check_due, is_newer, last_checked,
    latest_release, lock,
};
use handyman_store::Timestamp;
use serde::Serialize;
use tauri::{AppHandle, Manager, State};
use tauri_plugin_notification::NotificationExt;

use crate::AppState;

/// How long GitHub has to answer.
const LIMIT: Duration = Duration::from_secs(20);

/// After a daily check gets no answer, the next try waits this long.
const RETRY_AFTER: Duration = Duration::from_secs(60 * 60);

/// One check at a time.
static CHECKING: AtomicBool = AtomicBool::new(false);

/// When the daily check last tried and got no answer.
static FAILED_AT: Mutex<Option<Instant>> = Mutex::new(None);

/// What a check found.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateView {
    current: String,
    latest: Release,
    newer: bool,
    checked_at: Timestamp,
}

/// The version running now and when a check last got an answer.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateState {
    current: String,
    last_checked: Option<Timestamp>,
}

/// Asks GitHub for the latest release and compares it with this version. Also says
/// whether a newer version is seen here for the first time.
fn check(app: &AppHandle) -> Result<(UpdateView, bool), String> {
    if CHECKING.swap(true, Ordering::SeqCst) {
        return Err("Already checking. Try again in a moment.".into());
    }
    let answer = ask_github(app);
    CHECKING.store(false, Ordering::SeqCst);
    answer
}

fn ask_github(app: &AppHandle) -> Result<(UpdateView, bool), String> {
    let current = app.package_info().version.to_string();
    let agent = format!("Handyman/{current} (Windows)");
    let text = handyman_win::fetch_text(LATEST_RELEASE, &agent, LIMIT).map_err(|error| match error.kind() {
        ErrorKind::TimedOut => {
            "GitHub didn't answer in time. Check the internet connection, then try again.".to_owned()
        }
        ErrorKind::Unsupported => "Checking for updates works only on Windows.".to_owned(),
        _ => format!("GitHub couldn't be reached: {error}"),
    })?;
    let latest = latest_release(&text)?;
    let now = Timestamp::now();
    let newer = is_newer(&latest.version, &current);
    let first_time = {
        let state = app.state::<AppState>();
        let store = lock(&state.store);
        checked(&store, now).map_err(|error| error.to_string())?;
        // Once seen, by the button or the daily check, a version isn't announced again.
        newer && announce_once(&store, &latest.version).map_err(|error| error.to_string())?
    };
    log::info!("Checked for updates: running {current}, latest is {}", latest.version);
    let view = UpdateView {
        current,
        latest,
        newer,
        checked_at: now,
    };
    Ok((view, first_time))
}

#[tauri::command]
pub async fn update_check(app: AppHandle) -> Result<UpdateView, String> {
    tauri::async_runtime::spawn_blocking(move || check(&app).map(|(view, _)| view))
        .await
        .map_err(|error| error.to_string())?
}

#[tauri::command]
pub fn update_state(app: AppHandle, state: State<'_, AppState>) -> Result<UpdateState, String> {
    Ok(UpdateState {
        current: app.package_info().version.to_string(),
        last_checked: last_checked(&lock(&state.store)).map_err(|error| error.to_string())?,
    })
}

/// Opens a release's page in the browser. Only Handyman's own release pages open.
#[tauri::command]
pub fn update_open(page: String) -> Result<(), String> {
    if page != RELEASES_PAGE && !page.starts_with(&format!("{RELEASES_PAGE}/")) {
        return Err("That isn't one of Handyman's release pages.".into());
    }
    handyman_win::open_link(&page).map_err(|error| format!("The browser couldn't be opened: {error}"))
}

/// Called by the clock. When the daily check is on and due, checks in the background, and
/// announces a newer version once with a notification.
pub fn tick(app: &AppHandle) {
    let due = {
        let state = app.state::<AppState>();
        daily_check_due(&lock(&state.store), Timestamp::now()).unwrap_or(false)
    };
    let waiting = FAILED_AT
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .is_some_and(|at| at.elapsed() < RETRY_AFTER);
    if !due || waiting || CHECKING.load(Ordering::SeqCst) {
        return;
    }
    let app = app.clone();
    std::thread::spawn(move || {
        let found = check(&app);
        let mut failed = FAILED_AT.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        match found {
            Ok((view, first_time)) => {
                *failed = None;
                drop(failed);
                if first_time {
                    let _ = app
                        .notification()
                        .builder()
                        .title(format!("Handyman {} is out", view.latest.version))
                        .body("Open Settings and press Check for updates to get it.")
                        .show();
                }
            }
            Err(why) => {
                *failed = Some(Instant::now());
                log::warn!("The daily update check got no answer: {why}");
            }
        }
    });
}
