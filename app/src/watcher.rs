//! The new-file watcher: runs a task when new files arrive in the folder it watches, such
//! as Downloads, once they have settled.
//!
//! A file counts as arrived when it is made or renamed into the folder (a finished
//! download is renamed from its `.crdownload` name). The task runs a little over two
//! minutes after the last file arrived, so a batch of files gives one run, and each file
//! is past the "changed in the last 2 minutes" check by then. While a task is waiting,
//! writes to files in its folder push the run back, so a slow copy is waited out.
//!
//! The watched folders come from the tasks: each task that is on and starts "When a new
//! file arrives" is watched. [`Watch::sync`] reads them again after anything that could
//! change them. A task new to the watcher, including every one when Handyman starts, runs
//! once a minute later, to catch files that arrived while it wasn't watching.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use handyman_engine::{NewFileTask, RunRequest, StartedBy, lock, new_file_tasks};
use handyman_safety::{expand_vars, same_path};
use notify::event::{ModifyKind, RenameMode};
use notify::{Event, EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use tauri::{AppHandle, Manager};

use crate::AppState;

/// How long after the last new file a task runs: past the 2 minutes a file must be left
/// alone before Handyman moves it.
const SETTLE: Duration = Duration::from_secs(130);
/// How long after a task starts being watched it runs once, to catch up.
const CATCH_UP: Duration = Duration::from_secs(60);
/// How often the waiting runs are looked at.
const TICK: Duration = Duration::from_secs(5);

enum Message {
    /// The tasks to watch for, read again.
    Tasks(Vec<NewFileTask>),
    /// Something changed in a watched folder.
    Seen(notify::Result<Event>),
}

/// What the watcher shares with the rest of the app.
pub struct Watch {
    to_watcher: Mutex<Option<Sender<Message>>>,
    /// Why a task's folder isn't watched, by task, such as a folder that doesn't exist.
    problems: Mutex<HashMap<i64, String>>,
}

impl Watch {
    pub fn new() -> Self {
        Watch {
            to_watcher: Mutex::new(None),
            problems: Mutex::new(HashMap::new()),
        }
    }

    /// Why this task doesn't run on new files right now, if it doesn't.
    pub fn problem(&self, task_id: i64) -> Option<String> {
        hold(&self.problems).get(&task_id).cloned()
    }

    /// Starts the watcher thread. Call once, after the app's state is managed.
    pub fn start(app: &AppHandle) {
        let (sender, receiver) = mpsc::channel();
        *hold(&app.state::<AppState>().watch.to_watcher) = Some(sender.clone());
        sync(app);
        let app = app.clone();
        std::thread::Builder::new()
            .name("handyman-watcher".into())
            .spawn(move || run(&app, &sender, &receiver))
            .expect("the watcher thread starts");
    }
}

/// Reads the tasks to watch again. Must not be called while the database is locked.
pub fn sync(app: &AppHandle) {
    let state = app.state::<AppState>();
    let tasks = new_file_tasks(&lock(&state.store), &state.modules).unwrap_or_default();
    if let Some(sender) = hold(&state.watch.to_watcher).as_ref() {
        let _ = sender.send(Message::Tasks(tasks));
    }
}

/// A watched folder and the tasks that watch it.
struct Folder {
    path: PathBuf,
    tasks: Vec<i64>,
}

fn run(app: &AppHandle, sender: &Sender<Message>, receiver: &Receiver<Message>) {
    let to_self = sender.clone();
    let mut watcher = match notify::recommended_watcher(move |seen| {
        let _ = to_self.send(Message::Seen(seen));
    }) {
        Ok(watcher) => watcher,
        Err(error) => {
            eprintln!("Handyman: watching folders can't start: {error}");
            return;
        }
    };
    let mut folders: Vec<Folder> = Vec::new();
    let mut known: HashSet<i64> = HashSet::new();
    // When each waiting task runs.
    let mut due: HashMap<i64, Instant> = HashMap::new();

    loop {
        match receiver.recv_timeout(TICK) {
            Ok(Message::Tasks(tasks)) => {
                let problems = rewatch(&mut watcher, &mut folders, &tasks);
                let now_known: HashSet<i64> = tasks.iter().map(|task| task.task_id).collect();
                for task in now_known.difference(&known) {
                    if !problems.contains_key(task) {
                        due.insert(*task, Instant::now() + CATCH_UP);
                    }
                }
                due.retain(|task, _| now_known.contains(task));
                known = now_known;
                *hold(&app.state::<AppState>().watch.problems) = problems;
            }
            Ok(Message::Seen(Ok(event))) => seen(&event, &folders, &mut due),
            Ok(Message::Seen(Err(error))) => eprintln!("Handyman: watching a folder failed: {error}"),
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
        let now = Instant::now();
        let state = app.state::<AppState>();
        // While tasks are paused, new files wait: they are sorted once tasks are back on.
        if crate::pause::is_paused(app) {
            continue;
        }
        due.retain(|task, at| {
            if *at > now {
                return true;
            }
            state.worker.queue(RunRequest::new(*task, StartedBy::NewFile));
            false
        });
    }
}

/// Watches the folders of these tasks in place of the ones before. Returns why any task's
/// folder can't be watched.
fn rewatch(watcher: &mut RecommendedWatcher, folders: &mut Vec<Folder>, tasks: &[NewFileTask]) -> HashMap<i64, String> {
    for folder in folders.drain(..) {
        let _ = watcher.unwatch(&folder.path);
    }
    let mut problems = HashMap::new();
    for task in tasks {
        for written in &task.folders {
            let path = expand_vars(written);
            if let Some(folder) = folders.iter_mut().find(|folder| same_path(&folder.path, &path)) {
                folder.tasks.push(task.task_id);
                continue;
            }
            let problem = if !path.is_dir() {
                Some(format!("{written} doesn't exist, so new files there can't start it."))
            } else {
                watcher
                    .watch(&path, RecursiveMode::NonRecursive)
                    .err()
                    .map(|error| format!("Handyman can't watch {written}: {error}"))
            };
            match problem {
                Some(problem) => {
                    problems.insert(task.task_id, problem);
                }
                None => folders.push(Folder {
                    path,
                    tasks: vec![task.task_id],
                }),
            }
        }
    }
    problems
}

/// A change in a watched folder: a new file sets its tasks to run once things settle, and
/// a write to a file pushes back a run that is already waiting.
fn seen(event: &Event, folders: &[Folder], due: &mut HashMap<i64, Instant>) {
    let arrived = match event.kind {
        EventKind::Create(_) | EventKind::Modify(ModifyKind::Name(RenameMode::To | RenameMode::Both)) => true,
        EventKind::Modify(ModifyKind::Data(_) | ModifyKind::Any) => false,
        _ => return,
    };
    // A rename from one name to another lists both; the new name is last.
    let Some(path) = event.paths.last() else {
        return;
    };
    if !path.is_file() {
        return;
    }
    let Some(parent) = path.parent() else {
        return;
    };
    let at = Instant::now() + SETTLE;
    for folder in folders.iter().filter(|folder| in_folder(parent, &folder.path)) {
        for task in &folder.tasks {
            if arrived {
                due.insert(*task, at);
            } else if let Some(waiting) = due.get_mut(task) {
                *waiting = (*waiting).max(at);
            }
        }
    }
}

fn in_folder(parent: &Path, folder: &Path) -> bool {
    parent == folder || same_path(parent, folder)
}

fn hold<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(test)]
mod tests {
    use super::*;
    use notify::event::{CreateKind, DataChange};

    fn event(kind: EventKind, paths: &[&Path]) -> Event {
        let mut event = Event::new(kind);
        for path in paths {
            event = event.add_path(path.to_path_buf());
        }
        event
    }

    #[test]
    fn a_new_file_sets_its_tasks_to_run_and_writes_push_the_run_back() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("report.pdf");
        std::fs::write(&file, b"x").unwrap();
        let folders = vec![Folder {
            path: dir.path().to_path_buf(),
            tasks: vec![1, 2],
        }];
        let mut due = HashMap::new();

        // A write with nothing waiting starts nothing.
        seen(
            &event(EventKind::Modify(ModifyKind::Data(DataChange::Any)), &[&file]),
            &folders,
            &mut due,
        );
        assert!(due.is_empty());

        seen(
            &event(EventKind::Create(CreateKind::File), &[&file]),
            &folders,
            &mut due,
        );
        assert_eq!(due.len(), 2);
        let first = due[&1];
        assert!(first > Instant::now() + SETTLE - Duration::from_secs(5));

        std::thread::sleep(Duration::from_millis(20));
        seen(&event(EventKind::Modify(ModifyKind::Any), &[&file]), &folders, &mut due);
        assert!(due[&1] > first);
    }

    #[test]
    fn a_finished_download_counts_by_its_new_name_and_folders_dont_count() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("setup.exe");
        std::fs::write(&file, b"x").unwrap();
        let sub = dir.path().join("Installers");
        std::fs::create_dir(&sub).unwrap();
        let folders = vec![Folder {
            path: dir.path().to_path_buf(),
            tasks: vec![7],
        }];
        let mut due = HashMap::new();

        seen(
            &event(EventKind::Create(CreateKind::Folder), &[&sub]),
            &folders,
            &mut due,
        );
        assert!(due.is_empty());

        let partial = dir.path().join("setup.exe.crdownload");
        seen(
            &event(
                EventKind::Modify(ModifyKind::Name(RenameMode::Both)),
                &[&partial, &file],
            ),
            &folders,
            &mut due,
        );
        assert!(due.contains_key(&7));
    }

    #[test]
    fn files_in_other_folders_start_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let other = tempfile::tempdir().unwrap();
        let file = other.path().join("a.txt");
        std::fs::write(&file, b"x").unwrap();
        let folders = vec![Folder {
            path: dir.path().to_path_buf(),
            tasks: vec![1],
        }];
        let mut due = HashMap::new();
        seen(&event(EventKind::Create(CreateKind::Any), &[&file]), &folders, &mut due);
        assert!(due.is_empty());
    }

    #[test]
    fn a_folder_that_doesnt_exist_is_a_problem_and_shared_folders_are_watched_once() {
        let dir = tempfile::tempdir().unwrap();
        let mut watcher = notify::recommended_watcher(|_| {}).unwrap();
        let mut folders = Vec::new();
        let here = dir.path().display().to_string();
        let missing = dir.path().join("gone").display().to_string();
        let tasks = vec![
            NewFileTask {
                task_id: 1,
                folders: vec![here.clone()],
            },
            NewFileTask {
                task_id: 2,
                folders: vec![here],
            },
            NewFileTask {
                task_id: 3,
                folders: vec![missing.clone()],
            },
        ];
        let problems = rewatch(&mut watcher, &mut folders, &tasks);
        assert_eq!(folders.len(), 1);
        assert_eq!(folders[0].tasks, vec![1, 2]);
        assert_eq!(
            problems.get(&3).map(String::as_str),
            Some(format!("{missing} doesn't exist, so new files there can't start it.").as_str())
        );
    }
}
