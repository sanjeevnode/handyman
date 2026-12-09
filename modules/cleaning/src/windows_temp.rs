//! Clear Windows Temp folder: `C:\Windows\Temp`, which only an administrator can open.
//!
//! Handyman doesn't run as administrator. When it can't open the folder, the plan holds
//! one item, and the run starts a second copy of Handyman as administrator for this one
//! job, after Windows asks. That copy works out the folder itself, makes the never-touch
//! rules again from the user's own entries, and deletes with the same code as Clear Temp
//! folder. It writes what happened to a file beside the job, which this copy reads back.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::Duration;

use handyman_module::{AppLists, Change, ItemOutcome, OwnFiles, PlanItem, StepPlan, StopFlag, Unseen, WorkContext};
use handyman_safety::{NeverTouch, same_path, size_text};
use handyman_win::AsAdmin;
use jiff::Timestamp;
use serde::{Deserialize, Serialize};

use crate::{Cleaning, delete_item, plan_temp_folder};

/// The argument that starts Handyman for one job as administrator, and nothing else.
pub const ADMIN_JOB: &str = "--admin-job";

/// This job's name, after [`ADMIN_JOB`].
const JOB_NAME: &str = "clear-windows-temp";

/// How long Windows' question and the clearing may take together.
const ADMIN_LIMIT: Duration = Duration::from_secs(30 * 60);

/// The group the preview shows the folder under.
const GROUP: &str = "Windows Temp";

/// Starts a program as administrator. [`handyman_win::run_as_admin`], or a stand-in in tests.
pub type AsAdminFn = fn(&Path, &[&str], Duration) -> std::io::Result<AsAdmin>;

/// What the administrator's copy is asked to do.
#[derive(Debug, Serialize, Deserialize)]
pub(crate) struct Job {
    /// The folder this copy meant. The administrator's copy works it out again and only
    /// goes ahead when the two agree.
    pub root: PathBuf,
    pub days: u32,
    /// The user's never-touch list, and what Undo put back.
    pub keep: Vec<PathBuf>,
}

/// What the administrator's copy did.
#[derive(Debug, Default, Serialize, Deserialize)]
pub(crate) struct JobResult {
    pub freed: u64,
    pub deleted: usize,
    pub left: usize,
    /// Why the first thing left stayed, such as a file in use.
    pub why_left: Option<String>,
    /// Why nothing could be done, such as the folder not opening.
    pub error: Option<String>,
}

/// `%SystemRoot%\Temp`, where Windows has it.
pub fn windows_temp() -> Option<PathBuf> {
    if !cfg!(windows) {
        return None;
    }
    let windows = std::env::var_os("SystemRoot")
        .or_else(|| std::env::var_os("windir"))
        .map_or_else(|| PathBuf::from(r"C:\Windows"), PathBuf::from);
    Some(windows.join("Temp"))
}

/// Runs a job given on Handyman's command line, as the copy started as administrator, and
/// returns the exit code. `None` when the arguments aren't a job, so Handyman starts as usual.
pub fn admin_job(args: &[String]) -> Option<i32> {
    match args {
        [flag, name, job] if flag == ADMIN_JOB && name == JOB_NAME => Some(match windows_temp() {
            Some(root) => run_job(&root, Path::new(job), Timestamp::now()),
            None => 2,
        }),
        [flag, ..] if flag == ADMIN_JOB => Some(2),
        _ => None,
    }
}

/// Clears `root` as the job file asks and writes the result beside it. 0 when the result
/// was written.
pub(crate) fn run_job(root: &Path, job_file: &Path, now: Timestamp) -> i32 {
    let Some(job) = fs::read_to_string(job_file)
        .ok()
        .and_then(|text| serde_json::from_str::<Job>(&text).ok())
    else {
        return 2;
    };
    // The job file sits in the user's Temp folder, where other programs can write, so the
    // folder to clear comes from Windows, never from the file alone.
    if !same_path(&job.root, root) {
        return 3;
    }
    let never_touch = NeverTouch::this_pc(&job.keep);
    let stop = StopFlag::new();
    let cx = WorkContext {
        stop: &stop,
        conditions: &[],
        never_touch: &never_touch,
        now,
        apps: AppLists::none(),
        own_files: OwnFiles::default(),
        prompt: &Unseen,
    };
    let mut result = JobResult::default();
    match plan_temp_folder(root, GROUP, &cx, job.days) {
        Ok(plan) => {
            // What the plan leaves, such as something on the never-touch list, stays too.
            result.left = plan.skipped.len();
            result.why_left = plan.skipped.first().map(|first| first.why.clone());
            for (index, item) in plan.items.iter().enumerate() {
                let Some(path) = &item.path else { continue };
                if let Err(why) = cx.never_touch.check(path) {
                    result.left += 1;
                    result.why_left.get_or_insert(why);
                    continue;
                }
                delete_item(index, item, path, &cx, &mut |_, outcome| match outcome {
                    ItemOutcome::Done { freed } => {
                        result.freed += freed;
                        result.deleted += 1;
                    }
                    ItemOutcome::Skipped(why) | ItemOutcome::Failed(why) if why != "It was already gone." => {
                        result.left += 1;
                        result.why_left.get_or_insert(why);
                    }
                    _ => {}
                });
            }
        }
        Err(error) => result.error = Some(error),
    }
    // Only a new file: never one, or a link, that something else put there first, which
    // would have this administrator's copy write over a file of its choosing.
    let written = serde_json::to_string(&result).ok().is_some_and(|text| {
        fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(result_file(job_file))
            .and_then(|mut file| file.write_all(text.as_bytes()))
            .is_ok()
    });
    if written { 0 } else { 2 }
}

/// Writes the job to a new file in the Temp folder, under a name no other file has.
fn write_job(job: &Job) -> Result<PathBuf, String> {
    let text = serde_json::to_string(job).map_err(|error| error.to_string())?;
    let failed = |error: std::io::Error| format!("Couldn't write the job for the administrator's copy: {error}.");
    let folder = std::env::temp_dir();
    for n in 0..1000 {
        let path = folder.join(format!("handyman-{JOB_NAME}-{}-{n}.json", std::process::id()));
        match fs::OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(mut file) => return file.write_all(text.as_bytes()).map(|()| path).map_err(failed),
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(failed(error)),
        }
    }
    Err("Couldn't find a free name for the administrator's job in the Temp folder.".into())
}

fn result_file(job_file: &Path) -> PathBuf {
    job_file.with_extension("result.json")
}

/// The one item for a folder this copy can't open.
pub(crate) fn admin_item(root: &Path, days: u32) -> StepPlan {
    StepPlan {
        items: vec![PlanItem {
            change: Change::DeleteForever,
            path: None,
            to: None,
            group: GROUP.into(),
            bytes: 0,
            modified: None,
            detail: Some(format!(
                "Files in {} older than {days} days. Windows asks for an administrator's yes first; only then can Handyman see what's there.",
                root.display()
            )),
        }],
        ..StepPlan::default()
    }
}

impl Cleaning {
    pub(crate) fn plan_windows_temp(&self, cx: &WorkContext<'_>, days: u32) -> Result<StepPlan, String> {
        let root = self
            .places
            .windows_temp
            .as_ref()
            .ok_or("Windows Temp is a Windows folder: this PC has none.")?;
        match fs::read_dir(root) {
            // Handyman is running as administrator, so it can look and clear as usual.
            Ok(_) => plan_temp_folder(root, GROUP, cx, days),
            Err(error) if error.kind() == std::io::ErrorKind::PermissionDenied => Ok(admin_item(root, days)),
            Err(error) => Err(format!("Couldn't open the Windows Temp folder: {error}.")),
        }
    }

    /// Clears Windows Temp through a copy of Handyman started as administrator.
    pub(crate) fn act_windows_temp_as_admin(
        &self,
        days: u32,
        index: usize,
        cx: &WorkContext<'_>,
        report: &mut dyn FnMut(usize, ItemOutcome),
    ) -> Result<(), String> {
        let root = self
            .places
            .windows_temp
            .clone()
            .ok_or("Windows Temp is a Windows folder: this PC has none.")?;
        let job = Job {
            root,
            days,
            keep: cx.never_touch.users_entries(),
        };
        let job_file = write_job(&job)?;
        let started = std::env::current_exe()
            .map_err(|error| format!("Couldn't find Handyman's own program file: {error}."))
            .and_then(|exe| {
                let job_arg = job_file.display().to_string();
                (self.as_admin)(&exe, &[ADMIN_JOB, JOB_NAME, &job_arg], ADMIN_LIMIT)
                    .map_err(|error| format!("Couldn't start Handyman as administrator: {error}."))
            });
        let result: Option<JobResult> = fs::read_to_string(result_file(&job_file))
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok());
        // Gone at once, so an answer to Windows' question that comes late finds no job.
        let _ = fs::remove_file(&job_file);
        let _ = fs::remove_file(result_file(&job_file));

        let outcome = match started {
            Err(why) => ItemOutcome::Failed(why),
            Ok(AsAdmin::Declined) => {
                ItemOutcome::Skipped("Windows didn't get an administrator's yes, so nothing was cleared.".into())
            }
            Ok(AsAdmin::TimedOut) => {
                ItemOutcome::Skipped("Nobody answered Windows' question in time, so nothing was cleared.".into())
            }
            Ok(AsAdmin::Ended(code)) => match result {
                Some(JobResult { error: Some(error), .. }) => ItemOutcome::Failed(error),
                Some(done) if code == 0 => {
                    report(index, ItemOutcome::Done { freed: done.freed });
                    let mut words = match done.deleted {
                        0 => "Nothing was old enough to clear.".to_string(),
                        1 => format!("Deleted 1 item, freeing {}.", size_text(done.freed)),
                        n => format!("Deleted {n} items, freeing {}.", size_text(done.freed)),
                    };
                    let why = done.why_left.as_deref().unwrap_or("It was in use.");
                    match done.left {
                        0 => {}
                        1 => words = format!("{words} 1 item stays. {why}"),
                        n => words = format!("{words} {n} items stay. The first: {why}"),
                    }
                    ItemOutcome::Output(words)
                }
                _ => ItemOutcome::Failed(format!(
                    "Handyman as administrator stopped without finishing (code {code})."
                )),
            },
        };
        report(index, outcome);
        Ok(())
    }
}
