use std::sync::Arc;
use std::time::Duration;

use handyman_module::{NeverTouch, StopFlag};
use handyman_ops::FolderBin;

use super::*;

const DAY: Duration = Duration::from_secs(86_400);

struct Setup {
    dir: tempfile::TempDir,
    bin: Arc<FolderBin>,
    cleaning: Cleaning,
}

impl Setup {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        for folder in ["temp", "screenshots", "downloads", "bin", "sharex"] {
            fs::create_dir(dir.path().join(folder)).unwrap();
        }
        let bin = Arc::new(FolderBin::new(dir.path().join("bin")));
        let places = Places {
            temp: Some(dir.path().join("temp")),
            screenshots: Some(dir.path().join("screenshots")),
            downloads: Some(dir.path().join("downloads")),
            cloud_roots: Vec::new(),
        };
        let cleaning = Cleaning::with(places, Box::new(bin.clone()));
        Setup { dir, bin, cleaning }
    }

    fn path(&self, relative: &str) -> PathBuf {
        fs::canonicalize(self.dir.path()).unwrap().join(relative)
    }

    /// Makes a file of `bytes` that last changed `days_old` days ago.
    fn file(&self, relative: &str, bytes: usize, days_old: u64) -> PathBuf {
        let path = self.path(relative);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, vec![0u8; bytes]).unwrap();
        handyman_safety::backdate(&path, SystemTime::now() - DAY * days_old as u32).unwrap();
        path
    }

    fn plan(&self, json: &str) -> StepPlan {
        self.plan_with(json, &NeverTouch::empty())
    }

    fn plan_with(&self, json: &str, never_touch: &NeverTouch) -> StepPlan {
        let step = step(json);
        self.cleaning.check_step(&step).unwrap();
        let stop = StopFlag::new();
        let cx = context(&stop, never_touch);
        self.cleaning.plan(&step, &cx).unwrap()
    }

    /// Acts on a plan and returns each item's outcomes, in order.
    fn act(&self, json: &str, plan: &StepPlan) -> Vec<(usize, ItemOutcome)> {
        let stop = StopFlag::new();
        let never_touch = NeverTouch::empty();
        let cx = context(&stop, &never_touch);
        let mut outcomes = Vec::new();
        self.cleaning
            .act(&step(json), &plan.items, &cx, &mut |index, outcome| {
                outcomes.push((index, outcome))
            })
            .unwrap();
        outcomes
    }
}

fn step(json: &str) -> Step {
    serde_json::from_str(json).unwrap()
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

fn paths(plan: &StepPlan) -> Vec<String> {
    let mut names: Vec<String> = plan
        .items
        .iter()
        .map(|item| {
            item.path
                .as_ref()
                .unwrap()
                .file_name()
                .unwrap()
                .to_string_lossy()
                .into_owned()
        })
        .collect();
    names.sort();
    names
}

const TEMP: &str = r#"{"type":"clearTemp"}"#;

#[test]
fn temp_clears_old_files_and_folders_for_good() {
    let setup = Setup::new();
    setup.file("temp/old.log", 100, 5);
    setup.file("temp/old-folder/a.bin", 30, 9);
    setup.file("temp/old-folder/deep/b.bin", 20, 9);
    setup.file("temp/new.log", 10, 0);
    // An installer still unpacking: one new file makes the whole folder new.
    setup.file("temp/installer/old.cab", 500, 9);
    setup.file("temp/installer/new.cab", 500, 0);

    let plan = setup.plan(TEMP);
    assert_eq!(paths(&plan), ["old-folder", "old.log"]);
    assert!(plan.items.iter().all(|item| item.change == Change::DeleteForever));
    assert_eq!(plan.total_bytes(), 150);

    let outcomes = setup.act(TEMP, &plan);
    let freed: u64 = outcomes
        .iter()
        .map(|(_, outcome)| match outcome {
            ItemOutcome::Done { freed } => *freed,
            other => panic!("{other:?}"),
        })
        .sum();
    assert_eq!(freed, 150);
    assert!(!setup.path("temp/old.log").exists());
    assert!(!setup.path("temp/old-folder").exists());
    assert!(setup.path("temp/new.log").exists());
    assert!(setup.path("temp/installer/old.cab").exists());
}

#[test]
fn temp_days_can_be_changed() {
    let setup = Setup::new();
    setup.file("temp/three-days.log", 1, 3);
    assert_eq!(paths(&setup.plan(TEMP)), ["three-days.log"]);
    assert!(paths(&setup.plan(r#"{"type":"clearTemp","olderThanDays":7}"#)).is_empty());
}

#[test]
fn never_touch_areas_are_listed_as_skipped_not_deleted() {
    let setup = Setup::new();
    let kept = setup.file("temp/keep-me/a.bin", 10, 9);
    let rules = NeverTouch::empty().listed(setup.path("temp/keep-me"));
    let plan = setup.plan_with(TEMP, &rules);
    assert!(plan.items.is_empty());
    assert_eq!(plan.skipped[0].why, "On your never-touch list.");

    // Added to the list after the preview: the run checks again.
    let plan = setup.plan(TEMP);
    let stop = StopFlag::new();
    let cx = context(&stop, &rules);
    let mut outcomes = Vec::new();
    setup
        .cleaning
        .act(&step(TEMP), &plan.items, &cx, &mut |_, outcome| outcomes.push(outcome))
        .unwrap();
    assert_eq!(outcomes, [ItemOutcome::Skipped("On your never-touch list.".into())]);
    assert!(kept.exists());
}

#[test]
fn a_file_that_changed_after_the_preview_stays() {
    let setup = Setup::new();
    setup.file("temp/folder/a.bin", 10, 9);
    let changed = setup.file("temp/folder/b.bin", 10, 9);
    let plan = setup.plan(TEMP);
    handyman_safety::backdate(&changed, SystemTime::now()).unwrap();

    let outcomes = setup.act(TEMP, &plan);
    assert_eq!(outcomes[0], (0, ItemOutcome::Done { freed: 10 }));
    assert!(matches!(&outcomes[1], (0, ItemOutcome::Skipped(why)) if why.contains("changed after the preview")));
    assert!(changed.exists());
}

const SCREENSHOTS: &str = r#"{"type":"clearOldScreenshots","olderThanDays":30}"#;

#[test]
fn screenshots_go_to_the_recycle_bin_and_renamed_ones_stay() {
    let setup = Setup::new();
    setup.file("screenshots/Screenshot 2026-10-01 101500.png", 40, 60);
    setup.file("screenshots/Screenshot (3).png", 10, 45);
    setup.file("screenshots/Login bug.png", 10, 60);
    setup.file("screenshots/Screenshot 2026-12-08 101500.png", 10, 1);
    // A month folder Organising made is looked in; a folder the user made is not.
    setup.file("screenshots/2026-10/Screenshot 2026-10-02 101500.png", 10, 60);
    setup.file("screenshots/Bugs/Screenshot 2026-10-03 101500.png", 10, 60);

    let plan = setup.plan(SCREENSHOTS);
    assert_eq!(
        paths(&plan),
        [
            "Screenshot (3).png",
            "Screenshot 2026-10-01 101500.png",
            "Screenshot 2026-10-02 101500.png"
        ],
        "renamed, new and screenshots in the user's own folders stay"
    );
    assert!(plan.items.iter().all(|item| item.change == Change::ToRecycleBin));
    assert_eq!(plan.items[0].group, "screenshots");

    let outcomes = setup.act(SCREENSHOTS, &plan);
    assert!(
        outcomes
            .iter()
            .all(|(_, outcome)| *outcome == ItemOutcome::Done { freed: 0 })
    );
    assert!(!setup.path("screenshots/Screenshot (3).png").exists());
    assert_eq!(setup.bin.items().len(), 3, "they can be restored from the Recycle Bin");
    assert!(setup.path("screenshots/Login bug.png").exists());
}

#[test]
fn own_files_are_deleted_for_good_when_the_user_chose_that() {
    let setup = Setup::new();
    setup.file("screenshots/Screenshot (3).png", 10, 45);
    setup.file("downloads/setup.exe", 300, 45);
    let stop = StopFlag::new();
    let never_touch = NeverTouch::empty();
    let cx = WorkContext {
        own_files: handyman_module::OwnFiles::DeleteForever,
        ..context(&stop, &never_touch)
    };
    for json in [SCREENSHOTS, r#"{"type":"clearOldDownloads","types":["installers"]}"#] {
        let step = step(json);
        let plan = setup.cleaning.plan(&step, &cx).unwrap();
        assert_eq!(plan.items.len(), 1, "{json}");
        assert_eq!(plan.items[0].change, Change::DeleteForever);
        let mut outcomes = Vec::new();
        setup
            .cleaning
            .act(&step, &plan.items, &cx, &mut |_, outcome| outcomes.push(outcome))
            .unwrap();
        assert!(
            matches!(outcomes[..], [ItemOutcome::Done { freed }] if freed > 0),
            "{outcomes:?}"
        );
    }
    assert!(setup.bin.items().is_empty(), "nothing went to the Recycle Bin");
    assert!(!setup.path("screenshots/Screenshot (3).png").exists());
    assert!(!setup.path("downloads/setup.exe").exists());
}

#[test]
fn screenshot_folders_can_be_added() {
    let setup = Setup::new();
    setup.file("sharex/firefox_Ab3dE5gH7j.png", 10, 60);
    setup.file("screenshots/firefox_Ab3dE5gH7j.png", 10, 60);
    let json = format!(
        r#"{{"type":"clearOldScreenshots","folders":[{:?},{:?}]}}"#,
        setup.path("sharex").display().to_string(),
        setup.path("missing").display().to_string()
    );
    let plan = setup.plan(&json);
    assert_eq!(plan.items.len(), 1, "ShareX names count only in added folders");
    assert_eq!(plan.items[0].group, "sharex");
    assert_eq!(plan.skipped[0].why, "This folder isn't there.");
}

const DOWNLOADS: &str = r#"{"type":"clearOldDownloads","olderThanDays":30,"types":["installers","diskImages"]}"#;

#[test]
fn downloads_clear_only_the_chosen_kinds() {
    let setup = Setup::new();
    setup.file("downloads/setup.exe", 300, 40);
    setup.file("downloads/Windows.ISO", 900, 90);
    setup.file("downloads/photos.zip", 100, 90);
    setup.file("downloads/tax return.pdf", 100, 90);
    setup.file("downloads/new-setup.msi", 100, 3);
    setup.file("downloads/folder/old-setup.exe", 100, 90);
    // Organising sorts installers into a folder of their own: they're found there too.
    setup.file("downloads/Installers/sorted-setup.exe", 200, 90);

    let plan = setup.plan(DOWNLOADS);
    assert_eq!(paths(&plan), ["Windows.ISO", "setup.exe", "sorted-setup.exe"]);
    assert_eq!(plan.items[0].group, "Disk images", "biggest first");
    assert_eq!(plan.items[1].group, "Installers");

    setup.act(DOWNLOADS, &plan);
    assert!(!setup.path("downloads/setup.exe").exists());
    assert!(setup.path("downloads/photos.zip").exists());
    assert!(setup.path("downloads/tax return.pdf").exists());
}

#[test]
fn a_file_gone_before_the_run_is_skipped() {
    let setup = Setup::new();
    let file = setup.file("downloads/setup.exe", 300, 40);
    let plan = setup.plan(DOWNLOADS);
    fs::remove_file(file).unwrap();
    assert_eq!(
        setup.act(DOWNLOADS, &plan),
        [(0, ItemOutcome::Skipped("It was already gone.".into()))]
    );
}

#[test]
fn a_onedrive_folder_shows_a_warning() {
    let mut setup = Setup::new();
    setup.cleaning.places.cloud_roots = vec![setup.path("")];
    let plan = setup.plan(DOWNLOADS);
    assert!(plan.warning.unwrap().contains("OneDrive"));
}

#[test]
fn the_recycle_bin_empties_only_what_was_deleted_long_ago() {
    let setup = Setup::new();
    let now = Timestamp::now();
    let long_ago = now - SignedDuration::from_hours(40 * 24);
    let yesterday = now - SignedDuration::from_hours(24);
    setup.bin.add("/c/old.txt", long_ago, 70);
    setup.bin.add("/c/oops.txt", yesterday, 5);

    let json = r#"{"type":"emptyRecycleBin","olderThanDays":30}"#;
    let plan = setup.plan(json);
    assert_eq!(paths(&plan), ["old.txt"]);
    assert_eq!(plan.items[0].modified, Some(long_ago));

    let outcomes = setup.act(json, &plan);
    assert_eq!(outcomes, [(0, ItemOutcome::Done { freed: 70 })]);
    assert_eq!(setup.bin.items().len(), 1, "yesterday's stays");

    assert_eq!(
        setup.plan(r#"{"type":"emptyRecycleBin"}"#).items.len(),
        1,
        "no days: everything"
    );
}

#[test]
fn something_restored_after_the_preview_is_skipped() {
    let setup = Setup::new();
    let item = setup
        .bin
        .add("/c/old.txt", Timestamp::now() - SignedDuration::from_hours(40 * 24), 7);
    let json = r#"{"type":"emptyRecycleBin","olderThanDays":30}"#;
    let plan = setup.plan(json);
    setup.bin.purge(&item).unwrap();
    assert_eq!(
        setup.act(json, &plan),
        [(0, ItemOutcome::Skipped("It's no longer in the Recycle Bin.".into()))]
    );
}

#[test]
fn stop_leaves_the_rest() {
    let setup = Setup::new();
    for name in ["a", "b", "c"] {
        setup.file(&format!("temp/{name}.log"), 1, 9);
    }
    let plan = setup.plan(TEMP);
    let stop = StopFlag::new();
    stop.stop();
    let never_touch = NeverTouch::empty();
    let mut outcomes = Vec::new();
    setup
        .cleaning
        .act(
            &step(TEMP),
            &plan.items,
            &context(&stop, &never_touch),
            &mut |_, outcome| outcomes.push(outcome),
        )
        .unwrap();
    assert!(outcomes.is_empty());
    assert!(setup.path("temp/a.log").exists());
}

#[test]
fn windows_temp_says_it_comes_later() {
    let setup = Setup::new();
    let stop = StopFlag::new();
    let never_touch = NeverTouch::empty();
    let error = setup
        .cleaning
        .plan(&step(r#"{"type":"clearWindowsTemp"}"#), &context(&stop, &never_touch))
        .unwrap_err();
    assert!(error.contains("later version"));
}

fn check(json: &str) -> Result<(), String> {
    Setup::new().cleaning.check_step(&step(json))
}

#[test]
fn days_are_optional_but_not_zero() {
    assert!(check(r#"{"type":"clearTemp"}"#).is_ok());
    assert!(check(r#"{"type":"emptyRecycleBin","olderThanDays":30}"#).is_ok());
    assert!(check(r#"{"type":"emptyRecycleBin","olderThanDays":0}"#).is_err());
    assert!(check(r#"{"type":"clearTemp","olderThanDays":5000000}"#).is_err());
}

#[test]
fn a_cutoff_before_the_earliest_time_clears_nothing() {
    // Saved before the limit, or written by hand: it must not crash the run.
    let now = Timestamp::now();
    assert_eq!(super::days_before(now, u32::MAX), Timestamp::MIN);
    assert!(super::cutoff(now, u32::MAX) <= std::time::SystemTime::UNIX_EPOCH);
}

#[test]
fn downloads_need_known_file_types() {
    assert!(check(r#"{"type":"clearOldDownloads","types":[]}"#).is_err());
    assert!(check(r#"{"type":"clearOldDownloads","types":["installers","archives"]}"#).is_ok());
    assert_eq!(
        check(r#"{"type":"clearOldDownloads","types":["zip"]}"#),
        Err("\"zip\" isn't a kind of file Handyman knows.".into())
    );
}

#[test]
fn added_screenshot_folders_need_full_paths() {
    assert!(check(r#"{"type":"clearOldScreenshots","folders":["ShareX"]}"#).is_err());
}

#[test]
fn typos_are_caught() {
    assert!(check(r#"{"type":"clearTemp","olderThan":2}"#).is_err());
}

#[test]
fn folder_variables_are_expanded() {
    let home = std::env::var("PATH").unwrap();
    assert_eq!(expand("%PATH%/x"), PathBuf::from(format!("{home}/x")));
    assert_eq!(
        expand("%NOT_A_VARIABLE_HANDYMAN%/x"),
        PathBuf::from("%NOT_A_VARIABLE_HANDYMAN%/x")
    );
    assert_eq!(expand("50%"), PathBuf::from("50%"));
}
