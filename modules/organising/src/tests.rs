use std::time::Duration;

use handyman_module::{NeverTouch, StopFlag};

use super::*;

const DAY: Duration = Duration::from_secs(86_400);

struct Setup {
    dir: tempfile::TempDir,
}

impl Setup {
    fn new() -> Self {
        Setup {
            dir: tempfile::tempdir().unwrap(),
        }
    }

    /// The test folder as the module writes paths: full, without Windows' `\\?\` form.
    fn root(&self) -> PathBuf {
        real_path(self.dir.path()).unwrap()
    }

    fn path(&self, relative: &str) -> PathBuf {
        relative.split('/').fold(self.root(), |path, part| path.join(part))
    }

    /// Makes a file that last changed `days_old` days ago.
    fn file(&self, relative: &str, days_old: u64) -> PathBuf {
        let path = self.path(relative);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, relative).unwrap();
        handyman_safety::backdate(&path, SystemTime::now() - DAY * days_old as u32).unwrap();
        path
    }

    fn module(&self) -> Organising {
        Organising::with(Places {
            downloads: Some(self.path("Downloads")),
            desktop: Some(self.path("Desktop")),
            screenshots: Some(self.path("Screenshots")),
        })
    }

    fn plan(&self, json: &str) -> StepPlan {
        self.plan_with(json, &NeverTouch::empty())
    }

    fn plan_with(&self, json: &str, never_touch: &NeverTouch) -> StepPlan {
        let step: Step = serde_json::from_str(json).unwrap();
        let module = self.module();
        module.check_step(&step).unwrap();
        let stop = StopFlag::new();
        module.plan(&step, &context(&stop, never_touch)).unwrap()
    }

    fn act(&self, plan: &StepPlan) -> Vec<(usize, ItemOutcome)> {
        let stop = StopFlag::new();
        let never_touch = NeverTouch::empty();
        let mut outcomes = Vec::new();
        self.module()
            .act(
                &Step::new("organiseDownloads"),
                &plan.items,
                &context(&stop, &never_touch),
                &mut |index, outcome| outcomes.push((index, outcome)),
            )
            .unwrap();
        outcomes
    }

    /// Each planned move as "from -> to", relative to the test folder.
    fn moves(&self, plan: &StepPlan) -> Vec<String> {
        plan.items
            .iter()
            .map(|item| {
                format!(
                    "{} -> {}",
                    self.relative(item.path.as_ref().unwrap()),
                    self.relative(item.to.as_ref().unwrap())
                )
            })
            .collect()
    }

    fn skipped(&self, plan: &StepPlan) -> Vec<(String, String)> {
        let mut found: Vec<(String, String)> = plan
            .skipped
            .iter()
            .map(|item| (self.relative(item.path.as_ref().unwrap()), item.why.clone()))
            .collect();
        found.sort();
        found
    }

    fn relative(&self, path: &Path) -> String {
        path.strip_prefix(self.root())
            .unwrap()
            .to_string_lossy()
            .replace('\\', "/")
    }
}

fn context<'a>(stop: &'a StopFlag, never_touch: &'a NeverTouch) -> WorkContext<'a> {
    WorkContext {
        stop,
        conditions: &[],
        never_touch,
        now: Timestamp::now(),
        apps: handyman_module::AppLists::none(),
        own_files: handyman_module::OwnFiles::default(),
        prompt: &handyman_module::Unseen,
    }
}

fn check(json: &str) -> Result<(), String> {
    Organising::with(Places::default()).check_step(&serde_json::from_str(json).unwrap())
}

#[test]
fn downloads_are_sorted_by_type() {
    let s = Setup::new();
    for name in [
        "cat.jpg",
        "lease.pdf",
        "photos.zip",
        "setup.exe",
        "song.mp3",
        "clip.mp4",
        "data.json",
    ] {
        s.file(&format!("Downloads/{name}"), 3);
    }
    // These stay: no known type, a folder, hidden and system files.
    s.file("Downloads/notes", 3);
    s.file("Downloads/save.dat", 3);
    s.file("Downloads/Project/readme.md", 3);
    s.file("Downloads/.hidden.txt", 3);
    s.file("Downloads/desktop.ini", 3);
    // These wait: still downloading, or only just arrived.
    s.file("Downloads/big.exe.crdownload", 0);
    s.file("Downloads/new.png", 0);

    let plan = s.plan(r#"{"type":"organiseDownloads"}"#);
    assert_eq!(
        s.moves(&plan),
        [
            "Downloads/photos.zip -> Downloads/Archives/photos.zip",
            "Downloads/song.mp3 -> Downloads/Audio/song.mp3",
            "Downloads/data.json -> Downloads/Code/data.json",
            "Downloads/lease.pdf -> Downloads/Documents/lease.pdf",
            "Downloads/cat.jpg -> Downloads/Images/cat.jpg",
            "Downloads/setup.exe -> Downloads/Installers/setup.exe",
            "Downloads/clip.mp4 -> Downloads/Videos/clip.mp4",
        ]
    );
    assert!(plan.items.iter().all(|item| item.change == Change::Move));
    assert_eq!(
        s.skipped(&plan),
        [
            (
                "Downloads/big.exe.crdownload".to_string(),
                "Still downloading, so it stays.".to_string()
            ),
            (
                "Downloads/new.png".to_string(),
                "Changed in the last 2 minutes, so it waits until it's finished.".to_string()
            ),
        ]
    );
}

#[test]
fn own_rules_come_first_and_kinds_can_be_picked() {
    let s = Setup::new();
    s.file("Downloads/Invoice-0042.pdf", 3);
    s.file("Downloads/lease.pdf", 3);
    s.file("Downloads/cat.jpg", 3);
    let plan =
        s.plan(r#"{"type":"organiseDownloads","rules":["invoice = Documents\\Invoices"],"kinds":["documents"]}"#);
    assert_eq!(
        s.moves(&plan),
        [
            "Downloads/lease.pdf -> Downloads/Documents/lease.pdf",
            "Downloads/Invoice-0042.pdf -> Downloads/Documents/Invoices/Invoice-0042.pdf",
        ]
    );
    assert_eq!(plan.items[1].group, "Documents\\Invoices");
}

#[test]
fn moves_never_replace_a_file() {
    let s = Setup::new();
    s.file("Downloads/cat.jpg", 3);
    s.file("Downloads/Images/cat.jpg", 9);
    let plan = s.plan(r#"{"type":"organiseDownloads"}"#);
    assert_eq!(s.moves(&plan), ["Downloads/cat.jpg -> Downloads/Images/cat (2).jpg"]);

    // Another cat arrived there after the preview: the move takes the next number.
    s.file("Downloads/Images/cat (2).jpg", 9);
    let outcomes = s.act(&plan);
    assert_eq!(
        outcomes,
        [(
            0,
            ItemOutcome::Moved {
                to: s.path("Downloads/Images/cat (3).jpg")
            }
        )]
    );
    assert_eq!(
        fs::read_to_string(s.path("Downloads/Images/cat (3).jpg")).unwrap(),
        "Downloads/cat.jpg"
    );
    assert_eq!(
        fs::read_to_string(s.path("Downloads/Images/cat.jpg")).unwrap(),
        "Downloads/Images/cat.jpg"
    );
    assert!(!s.path("Downloads/cat.jpg").exists());
}

#[test]
fn a_file_that_changed_or_went_is_left() {
    let s = Setup::new();
    s.file("Downloads/a.pdf", 3);
    s.file("Downloads/b.pdf", 3);
    let plan = s.plan(r#"{"type":"organiseDownloads"}"#);
    s.file("Downloads/a.pdf", 0);
    fs::remove_file(s.path("Downloads/b.pdf")).unwrap();
    assert_eq!(
        s.act(&plan),
        [
            (
                0,
                ItemOutcome::Skipped("It changed after the preview, so it stayed.".into())
            ),
            (1, ItemOutcome::Skipped("It was already gone.".into())),
        ]
    );
    assert!(s.path("Downloads/a.pdf").exists());
}

#[test]
fn the_desktop_keeps_its_shortcuts() {
    let s = Setup::new();
    s.file("Desktop/Chrome.lnk", 3);
    s.file("Desktop/Docs.url", 3);
    s.file("Desktop/todo.txt", 3);
    let plan = s.plan(r#"{"type":"organiseDesktop"}"#);
    assert_eq!(s.moves(&plan), ["Desktop/todo.txt -> Desktop/Documents/todo.txt"]);
}

#[test]
fn any_folder_can_be_organised() {
    let s = Setup::new();
    s.file("Scans/page1.pdf", 3);
    let folder = s.path("Scans").display().to_string().replace('\\', "\\\\");
    let plan = s.plan(&format!(r#"{{"type":"organiseFolder","folder":"{folder}"}}"#));
    assert_eq!(s.moves(&plan), ["Scans/page1.pdf -> Scans/Documents/page1.pdf"]);
}

#[test]
fn never_touch_wins() {
    let s = Setup::new();
    s.file("Downloads/a.pdf", 3);
    s.file("Downloads/b.jpg", 3);
    let never_touch = NeverTouch::empty().listed(s.path("Downloads/Images"));
    let plan = s.plan_with(r#"{"type":"organiseDownloads"}"#, &never_touch);
    assert_eq!(s.moves(&plan), ["Downloads/a.pdf -> Downloads/Documents/a.pdf"]);
    assert_eq!(s.skipped(&plan)[0].0, "Downloads/b.jpg");
}

#[test]
fn screenshots_go_into_month_folders() {
    let s = Setup::new();
    let now = Timestamp::now().to_zoned_datetime(TimeZone::try_system().unwrap_or(TimeZone::UTC));
    let this_month = month_folder((now.year(), now.month()));
    s.file("Screenshots/Screenshot 2025-11-03 101500.png", 3);
    s.file("Screenshots/IMG_20250102_0900.jpg", 3);
    s.file(&format!("Screenshots/Screenshot {this_month}-01 090000.png"), 3);
    s.file("Screenshots/notes.txt", 3);
    s.file("Screenshots/2025-10/Screenshot 2025-10-01 090000.png", 3);

    let plan = s.plan(r#"{"type":"sortScreenshotsByMonth"}"#);
    assert_eq!(
        s.moves(&plan),
        [
            "Screenshots/IMG_20250102_0900.jpg -> Screenshots/2025-01/IMG_20250102_0900.jpg",
            "Screenshots/Screenshot 2025-11-03 101500.png -> Screenshots/2025-11/Screenshot 2025-11-03 101500.png",
        ]
    );
    let plan = s.plan(r#"{"type":"sortScreenshotsByMonth","leaveThisMonth":false}"#);
    assert_eq!(plan.items.len(), 3);
    assert_eq!(plan.items[2].group, this_month);
}

#[test]
fn settings_are_checked() {
    assert!(check(r#"{"type":"organiseDownloads"}"#).is_ok());
    assert!(check(r#"{"type":"organiseDownloads","kinds":["images"],"rules":["tax = Tax"]}"#).is_ok());
    assert!(check(r#"{"type":"organiseDownloads","folder":"C:\\x"}"#).is_err());
    assert!(check(r#"{"type":"organiseDownloads","kinds":["fonts"]}"#).is_err());
    assert!(check(r#"{"type":"organiseDownloads","rules":["tax Tax"]}"#).is_err());
    assert!(check(r#"{"type":"organiseFolder","folder":""}"#).is_err());
    assert!(check(r#"{"type":"organiseFolder","folder":"Scans"}"#).is_err());
    let full = if cfg!(windows) { r"D:\\Scans" } else { "/scans" };
    assert!(check(&format!(r#"{{"type":"organiseFolder","folder":"{full}"}}"#)).is_ok());
    assert!(check(r#"{"type":"sortScreenshotsByMonth","leaveThisMonth":false}"#).is_ok());
    assert!(check(r#"{"type":"sortScreenshotsByMonth","folder":"x"}"#).is_err());
}

#[test]
fn ready_made_tasks_watch_their_folders() {
    let s = Setup::new();
    let made = s.module().ready_made();
    let ids: Vec<_> = made.iter().map(|recipe| recipe.builtin.clone().unwrap()).collect();
    assert_eq!(
        ids,
        ["organise-downloads", "organise-desktop", "sort-screenshots-by-month"]
    );
    assert_eq!(
        made[0].when,
        [Trigger::NewFile {
            folder: s.path("Downloads").display().to_string()
        }]
    );
    assert!(made.iter().all(|recipe| !recipe.enabled));
    assert!(made.iter().all(|recipe| recipe.check().is_ok()));
}
