//! Tasks as files, and the diagnostics file: exporting and importing one task's recipe,
//! backing up and restoring every task and setting, and saving what a bug report needs.
//!
//! Windows' own Save and Open boxes ask where. A file read in is shown in full before
//! anything is saved: an imported task arrives off, and a restore first keeps a copy of
//! what it replaces.

use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};

use handyman_engine::{
    Incoming, LARGEST_FILE, RestorePlan, backup_file, general, import_recipe, lock, make_backup, modules_on,
    never_touch_list, own_files, paused, plan_restore, read_backup, read_recipe, recipe_file, restore_backup,
};
use handyman_store::Timestamp;
use handyman_tasks::Recipe;
use jiff::tz::TimeZone;
use serde::Serialize;
use tauri::{AppHandle, Manager, State};
use tauri_plugin_dialog::DialogExt;

use crate::AppState;

type Answer<T> = Result<T, String>;

/// Handyman's tasks and backups are JSON.
const TASK_FILES: (&str, &[&str]) = ("Handyman files", &["json"]);
const TEXT_FILES: (&str, &[&str]) = ("Text files", &["txt"]);

/// Copies of what a restore replaced, kept in the data folder. The newest few stay.
const RESTORE_COPIES: &str = "backups";
const RESTORE_COPIES_KEPT: usize = 5;

/// How much of the log goes into the diagnostics file.
const LOG_IN_DIAGNOSTICS: u64 = 2 * 1024 * 1024;

/// The runs listed in the diagnostics file, newest first.
const RUNS_IN_DIAGNOSTICS: u32 = 30;

fn text(error: impl ToString) -> String {
    error.to_string()
}

fn today() -> jiff::ZonedDateTime {
    Timestamp::now().to_zoned_datetime(TimeZone::try_system().unwrap_or(TimeZone::UTC))
}

/// A task's name made safe as a file name.
fn file_name(name: &str) -> String {
    let safe: String = name
        .chars()
        .map(|c| {
            if c.is_control() || r#"<>:"/\|?*"#.contains(c) {
                ' '
            } else {
                c
            }
        })
        .collect();
    let safe = safe.split_whitespace().collect::<Vec<_>>().join(" ");
    let safe = safe.trim_end_matches(['.', ' ']);
    if safe.is_empty() {
        "Task".into()
    } else {
        safe.chars().take(80).collect()
    }
}

/// Asks where to save, with Windows' Save box. None when cancelled.
async fn save_where(app: &AppHandle, title: &str, name: String, filter: (&str, &[&str])) -> Answer<Option<PathBuf>> {
    let dialog = app
        .dialog()
        .file()
        .set_title(title)
        .set_file_name(name)
        .add_filter(filter.0, filter.1);
    tauri::async_runtime::spawn_blocking(move || dialog.blocking_save_file().and_then(|path| path.into_path().ok()))
        .await
        .map_err(text)
}

/// Asks which file to open, with Windows' Open box. None when cancelled.
async fn open_which(app: &AppHandle, title: &str) -> Answer<Option<PathBuf>> {
    let dialog = app
        .dialog()
        .file()
        .set_title(title)
        .add_filter(TASK_FILES.0, TASK_FILES.1);
    tauri::async_runtime::spawn_blocking(move || dialog.blocking_pick_file().and_then(|path| path.into_path().ok()))
        .await
        .map_err(text)
}

fn read_file(path: &Path) -> Answer<String> {
    let size = std::fs::metadata(path)
        .map_err(|error| format!("{} couldn't be opened: {error}", path.display()))?
        .len();
    if size > LARGEST_FILE {
        return Err("This file is too big to be one of Handyman's.".into());
    }
    std::fs::read_to_string(path).map_err(|error| format!("{} couldn't be read: {error}", path.display()))
}

fn write_file(path: &Path, contents: &str) -> Answer<()> {
    std::fs::write(path, contents).map_err(|error| format!("{} couldn't be saved: {error}", path.display()))
}

fn shown(path: &Path) -> String {
    path.display().to_string()
}

/// Saves a task as a recipe file. Returns where, or None when cancelled.
#[tauri::command]
pub async fn recipe_export(app: AppHandle, id: i64) -> Answer<Option<String>> {
    let (file, name) = {
        let state = app.state::<AppState>();
        let store = lock(&state.store);
        let task = store.task(id).map_err(text)?.ok_or("That task no longer exists.")?;
        (recipe_file(&store, id).map_err(text)?, task.name)
    };
    let Some(path) = save_where(&app, "Export task", format!("{}.json", file_name(&name)), TASK_FILES).await? else {
        return Ok(None);
    };
    write_file(&path, &file)?;
    log::info!("Exported task {id} to a recipe file");
    Ok(Some(shown(&path)))
}

/// A recipe file, read and checked, for the user to look over before it is added.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportView {
    path: String,
    /// The file as it is, to show in full.
    file: String,
    #[serde(flatten)]
    incoming: Incoming,
}

/// Opens a recipe file to import. Nothing is saved yet. None when cancelled.
#[tauri::command]
pub async fn recipe_open(app: AppHandle) -> Answer<Option<ImportView>> {
    let Some(path) = open_which(&app, "Import a task").await? else {
        return Ok(None);
    };
    let file = read_file(&path)?;
    let state = app.state::<AppState>();
    let incoming = read_recipe(&lock(&state.store), &state.modules, &file).map_err(text)?;
    Ok(Some(ImportView {
        path: shown(&path),
        file,
        incoming,
    }))
}

/// Adds an imported task, off. Returns its id.
#[tauri::command]
pub fn recipe_import(app: AppHandle, state: State<'_, AppState>, recipe: Recipe) -> Answer<i64> {
    let task = import_recipe(&lock(&state.store), &state.modules, &recipe, Timestamp::now()).map_err(text)?;
    log::info!("Imported task {} from a recipe file, off", task.id);
    crate::tasks_changed(&app);
    Ok(task.id)
}

/// Where a backup went, and what it holds.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupSaved {
    path: String,
    tasks: usize,
    settings: usize,
    /// Tasks that couldn't be read, and so aren't in it.
    unreadable: usize,
}

fn version(app: &AppHandle) -> String {
    app.package_info().version.to_string()
}

/// Saves every task and setting as one file. None when cancelled.
#[tauri::command]
pub async fn backup_save(app: AppHandle) -> Answer<Option<BackupSaved>> {
    let (backup, unreadable) = {
        let state = app.state::<AppState>();
        make_backup(&lock(&state.store), &version(&app), Timestamp::now()).map_err(text)?
    };
    let name = format!("Handyman backup {}.json", today().strftime("%Y-%m-%d"));
    let Some(path) = save_where(&app, "Back up Handyman", name, TASK_FILES).await? else {
        return Ok(None);
    };
    write_file(&path, &backup_file(&backup))?;
    log::info!(
        "Backed up {} tasks and {} settings",
        backup.tasks.len(),
        backup.settings.len()
    );
    Ok(Some(BackupSaved {
        path: shown(&path),
        tasks: backup.tasks.len(),
        settings: backup.settings.len(),
        unreadable,
    }))
}

/// A backup file, read and checked, with what restoring it would do.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupView {
    path: String,
    /// Says whether the file changed between opening it and restoring it.
    fingerprint: String,
    plan: RestorePlan,
}

fn fingerprint(file: &str) -> String {
    let mut hasher = DefaultHasher::new();
    file.hash(&mut hasher);
    format!("{:016x}", hasher.finish())
}

/// Opens a backup and works out what restoring it would do. Nothing changes yet. None
/// when cancelled.
#[tauri::command]
pub async fn backup_open(app: AppHandle) -> Answer<Option<BackupView>> {
    let Some(path) = open_which(&app, "Restore a backup").await? else {
        return Ok(None);
    };
    let file = read_file(&path)?;
    let backup = read_backup(&file).map_err(text)?;
    let state = app.state::<AppState>();
    let plan = plan_restore(&lock(&state.store), &state.modules, &backup).map_err(text)?;
    Ok(Some(BackupView {
        path: shown(&path),
        fingerprint: fingerprint(&file),
        plan,
    }))
}

/// What a restore did.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Restored {
    tasks: usize,
    /// Where the tasks and settings it replaced were saved first.
    kept_at: String,
}

/// Replaces every task and setting with the backup's. What was here is saved first, in
/// the data folder's `backups`.
#[tauri::command]
pub fn backup_restore(
    app: AppHandle,
    state: State<'_, AppState>,
    path: String,
    fingerprint: String,
) -> Answer<Restored> {
    if state.worker.running().is_some() {
        return Err("A task is running. Let it finish, or stop it, then restore.".into());
    }
    let file = read_file(Path::new(&path))?;
    if self::fingerprint(&file) != fingerprint {
        return Err("The file changed after it was opened. Open it again to see what it brings now.".into());
    }
    let backup = read_backup(&file).map_err(text)?;
    let kept_at = keep_a_copy(&app, &state)?;
    let plan = restore_backup(&lock(&state.store), &state.modules, &backup, Timestamp::now()).map_err(text)?;
    state.worker.previews().clear();
    log::info!(
        "Restored a backup from Handyman {}: {} tasks, {} left out",
        plan.made_with,
        plan.tasks.len(),
        plan.left_out.len()
    );
    crate::tasks_changed(&app);
    Ok(Restored {
        tasks: plan.tasks.len(),
        kept_at: shown(&kept_at),
    })
}

/// Saves the tasks and settings as they are now, before a restore replaces them, and
/// forgets all but the newest few such copies.
fn keep_a_copy(app: &AppHandle, state: &AppState) -> Answer<PathBuf> {
    let folder = app.path().app_data_dir().map_err(text)?.join(RESTORE_COPIES);
    std::fs::create_dir_all(&folder).map_err(|error| format!("{} couldn't be made: {error}", folder.display()))?;
    let (backup, _) = make_backup(&lock(&state.store), &version(app), Timestamp::now()).map_err(text)?;
    let path = folder.join(format!("Before restore {}.json", today().strftime("%Y-%m-%d %H%M%S")));
    write_file(&path, &backup_file(&backup))?;

    let mut copies: Vec<PathBuf> = std::fs::read_dir(&folder)
        .map(|entries| {
            entries
                .filter_map(|entry| entry.ok().map(|entry| entry.path()))
                .filter(|path| {
                    path.file_name()
                        .and_then(|name| name.to_str())
                        .is_some_and(|name| name.starts_with("Before restore ") && name.ends_with(".json"))
                })
                .collect()
        })
        .unwrap_or_default();
    // The names hold the date and time, so they sort oldest first.
    copies.sort();
    for old in copies.iter().rev().skip(RESTORE_COPIES_KEPT) {
        let _ = std::fs::remove_file(old);
    }
    Ok(path)
}

/// Saves a text file for a bug report: the version, Windows' version, how Handyman is set
/// up (without folder names), the last runs and the log. None when cancelled.
#[tauri::command]
pub async fn diagnostics_save(app: AppHandle) -> Answer<Option<String>> {
    let report = diagnostics(&app)?;
    let name = format!("Handyman diagnostics {}.txt", today().strftime("%Y-%m-%d"));
    let Some(path) = save_where(&app, "Export diagnostics", name, TEXT_FILES).await? else {
        return Ok(None);
    };
    write_file(&path, &report)?;
    Ok(Some(shown(&path)))
}

fn diagnostics(app: &AppHandle) -> Answer<String> {
    use std::fmt::Write as _;

    let state = app.state::<AppState>();
    let zone = TimeZone::try_system().unwrap_or(TimeZone::UTC);
    let local = |at: Timestamp| {
        at.to_zoned_datetime(zone.clone())
            .strftime("%Y-%m-%d %H:%M:%S")
            .to_string()
    };
    let mut out = String::new();
    let _ = writeln!(out, "Handyman diagnostics");
    let _ = writeln!(out, "Saved: {}", today().strftime("%Y-%m-%d %H:%M:%S %:z"));
    let _ = writeln!(out, "Version: {}", version(app));
    let _ = writeln!(
        out,
        "Windows: {}",
        handyman_win::windows_version().unwrap_or_else(|| "unknown".into())
    );
    {
        let store = lock(&state.store);
        let on = modules_on(&store, &state.modules).map_err(text)?;
        let names: Vec<&str> = state
            .modules
            .modules()
            .filter(|module| on.contains(&module.info().id))
            .map(|module| module.info().name)
            .collect();
        let _ = writeln!(out, "Modules on: {}", names.join(", "));
        let tasks = store.tasks().map_err(text)?;
        let enabled = tasks.iter().filter(|task| task.enabled).count();
        let _ = writeln!(out, "Tasks: {}, {enabled} on", tasks.len());
        let paused = paused(&store, Timestamp::now()).map_err(text)?.is_some();
        let _ = writeln!(out, "Paused: {}", if paused { "yes" } else { "no" });
        let general = general(&store).map_err(text)?;
        let _ = writeln!(
            out,
            "Settings: Activity kept {}, notifications {}, daily update check {}, own files {}",
            general
                .activity_days
                .map_or("always".into(), |days| format!("{days} days")),
            if general.quiet {
                "only when needed"
            } else {
                "after every run"
            },
            if general.check_for_updates { "on" } else { "off" },
            serde_json::to_string(&own_files(&store).map_err(text)?).unwrap_or_default(),
        );
        let never_touch = never_touch_list(&store)
            .map(|list| list.len().to_string())
            .unwrap_or_else(|_| "unreadable".into());
        let _ = writeln!(out, "Never touch: {never_touch} folders or files");
        let _ = writeln!(out, "Database schema: {}", store.schema_version().map_err(text)?);

        let _ = writeln!(out, "\nLast runs, newest first");
        for run in store.runs(RUNS_IN_DIAGNOSTICS, None).map_err(text)? {
            let _ = writeln!(
                out,
                "{}  {}  by {}  {}  {}",
                local(run.started_at),
                run.task_name.as_deref().unwrap_or("(no name)"),
                run.started_by,
                run.outcome.map_or("running", |outcome| outcome.as_str()),
                run.summary.as_deref().unwrap_or(""),
            );
        }
    }
    let folder = app.path().app_data_dir().map_err(text)?.join(crate::LOG_FOLDER);
    let _ = writeln!(out, "\nLog");
    out.push_str(&crate::logfile::read(&folder, LOG_IN_DIAGNOSTICS));
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn task_names_become_safe_file_names() {
        assert_eq!(file_name("Clear Temp folder"), "Clear Temp folder");
        assert_eq!(file_name("Back up: D:\\code / *.rs?"), "Back up D code .rs");
        assert_eq!(file_name("Tidy..."), "Tidy");
        assert_eq!(file_name("   "), "Task");
        assert_eq!(file_name(&"a".repeat(200)).len(), 80);
    }

    #[test]
    fn the_fingerprint_changes_with_the_file() {
        assert_eq!(fingerprint("{}"), fingerprint("{}"));
        assert_ne!(fingerprint("{}"), fingerprint("{ }"));
    }
}
