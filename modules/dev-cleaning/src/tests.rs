use std::time::Duration;

use handyman_module::{NeverTouch, StopFlag};

use super::*;

const DAY: Duration = Duration::from_secs(86_400);

struct Setup {
    dir: tempfile::TempDir,
    module: DevCleaning,
}

impl Setup {
    fn new() -> Self {
        Setup {
            dir: tempfile::tempdir().unwrap(),
            module: DevCleaning::with(Places::default()),
        }
    }

    /// The test folder as the module writes paths: full, without Windows' `\\?\` form.
    fn root(&self) -> PathBuf {
        handyman_safety::real_path(self.dir.path()).unwrap()
    }

    fn path(&self, relative: &str) -> PathBuf {
        self.root().join(relative)
    }

    /// Makes a file of `bytes` that last changed `days_old` days ago.
    fn file(&self, relative: &str, bytes: usize, days_old: u64) -> PathBuf {
        let path = self.path(relative);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, vec![0u8; bytes]).unwrap();
        handyman_safety::backdate(&path, SystemTime::now() - DAY * days_old as u32).unwrap();
        path
    }

    fn step(&self, extra: &str) -> Step {
        let root = self.root().display().to_string().replace('\\', "\\\\");
        serde_json::from_str(&format!(
            r#"{{"type":"cleanProjectFolders","roots":["{root}"]{extra}}}"#
        ))
        .unwrap()
    }

    fn plan(&self, extra: &str, conditions: &[Condition]) -> StepPlan {
        let step = self.step(extra);
        self.module.check_step(&step).unwrap();
        let stop = StopFlag::new();
        let never_touch = NeverTouch::empty();
        self.module
            .plan(&step, &context(&stop, &never_touch, conditions))
            .unwrap()
    }

    fn act(&self, plan: &StepPlan) -> Vec<(usize, ItemOutcome)> {
        let stop = StopFlag::new();
        let never_touch = NeverTouch::empty();
        let mut outcomes = Vec::new();
        self.module
            .act(
                &self.step(""),
                &plan.items,
                &context(&stop, &never_touch, &[]),
                &mut |index, outcome| outcomes.push((index, outcome)),
            )
            .unwrap();
        outcomes
    }

    /// The planned folders, relative to the root, with `/` between parts.
    fn planned(&self, plan: &StepPlan) -> Vec<String> {
        let mut found: Vec<String> = plan
            .items
            .iter()
            .map(|item| self.relative(item.path.as_ref().unwrap()))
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

fn context<'a>(stop: &'a StopFlag, never_touch: &'a NeverTouch, conditions: &'a [Condition]) -> WorkContext<'a> {
    WorkContext {
        stop,
        conditions,
        never_touch,
        now: Timestamp::now(),
        apps: handyman_module::AppLists::none(),
        own_files: handyman_module::OwnFiles::default(),
        prompt: &handyman_module::Unseen,
    }
}

fn check(json: &str) -> Result<(), String> {
    DevCleaning::with(Places::default()).check_step(&serde_json::from_str(json).unwrap())
}

#[test]
fn project_folders_need_a_full_root_and_known_types() {
    let root = if cfg!(windows) { r"D:\\code" } else { "/code" };
    assert!(
        check(&format!(
            r#"{{"type":"cleanProjectFolders","roots":["{root}"],"projectTypes":["node"]}}"#
        ))
        .is_ok()
    );
    assert!(check(r#"{"type":"cleanProjectFolders","roots":[]}"#).is_err());
    assert!(check(r#"{"type":"cleanProjectFolders","roots":["  "]}"#).is_err());
    assert!(check(r#"{"type":"cleanProjectFolders","roots":["code"]}"#).is_err());
    assert!(
        check(&format!(
            r#"{{"type":"cleanProjectFolders","roots":["{root}"],"projectTypes":["cobol"]}}"#
        ))
        .is_err()
    );
}

#[test]
fn package_caches_need_known_tools() {
    assert!(check(r#"{"type":"clearPackageCaches","tools":["npm","cargo"]}"#).is_ok());
    assert!(check(r#"{"type":"clearPackageCaches","tools":["brew"]}"#).is_err());
}

#[test]
fn finds_build_folders_next_to_their_markers() {
    let s = Setup::new();
    s.file("shop/package.json", 10, 30);
    s.file("shop/src/app.js", 10, 30);
    s.file("shop/node_modules/left-pad/index.js", 4000, 30);
    s.file("shop/.next/cache/page.js", 300, 30);
    s.file("shop/dist/out.js", 50, 30);
    s.file("api/Cargo.toml", 10, 40);
    s.file("api/src/main.rs", 10, 40);
    s.file("api/target/debug/api.exe", 9000, 40);
    s.file("habit/pubspec.yaml", 10, 20);
    s.file("habit/lib/main.dart", 10, 20);
    s.file("habit/build/app.apk", 700, 20);
    s.file("habit/.dart_tool/package_config.json", 70, 20);
    s.file("habit/android/build.gradle", 10, 20);
    s.file("habit/android/.gradle/8.0/file.bin", 80, 20);
    s.file("billing/Billing.csproj", 10, 25);
    s.file("billing/Program.cs", 10, 25);
    s.file("billing/bin/Debug/billing.dll", 600, 25);
    s.file("billing/obj/project.assets.json", 60, 25);
    // A folder called build with no marker beside it is never touched.
    s.file("notes/build/keep.txt", 10, 90);

    let plan = s.plan("", &[]);
    assert_eq!(
        s.planned(&plan),
        [
            "api/target",
            "billing/bin",
            "billing/obj",
            "habit/.dart_tool",
            "habit/android/.gradle",
            "habit/build",
            "shop/.next",
            "shop/node_modules",
        ]
    );
    let modules = plan.items.iter().find(|item| item.group == "node_modules").unwrap();
    assert_eq!(modules.bytes, 4000);
    assert_eq!(modules.change, Change::DeleteForever);
    assert_eq!(
        modules.detail.as_deref(),
        Some("Made again by npm install and your next build.")
    );
    // Biggest first.
    assert_eq!(s.relative(plan.items[0].path.as_ref().unwrap()), "api/target");
}

#[test]
fn optional_folders_only_when_asked() {
    let s = Setup::new();
    s.file("site/package.json", 10, 30);
    s.file("site/dist/out.js", 50, 30);
    s.file("site/build/out.js", 50, 30);
    s.file("tool/requirements.txt", 10, 30);
    s.file("tool/.venv/lib/site.py", 500, 30);
    s.file("tool/pkg/__pycache__/mod.pyc", 30, 30);
    s.file("tool/pkg/deep/.pytest_cache/v", 5, 30);

    assert_eq!(
        s.planned(&s.plan("", &[])),
        ["tool/pkg/__pycache__", "tool/pkg/deep/.pytest_cache"]
    );
    assert_eq!(
        s.planned(&s.plan(r#","alsoOutput":true,"alsoVenvs":true"#, &[])),
        [
            "site/build",
            "site/dist",
            "tool/.venv",
            "tool/pkg/__pycache__",
            "tool/pkg/deep/.pytest_cache"
        ]
    );
    let plan = s.plan(r#","alsoVenvs":true"#, &[]);
    let detail = |group: &str| {
        plan.items
            .iter()
            .find(|item| item.group == group)
            .unwrap()
            .detail
            .clone()
    };
    assert_eq!(detail(".venv").as_deref(), Some(projects::VENV_RESTORE));
    assert_eq!(
        detail("__pycache__").as_deref(),
        Some("Python and its tools make these again when they run.")
    );
}

#[test]
fn only_the_kinds_picked() {
    let s = Setup::new();
    s.file("shop/package.json", 10, 30);
    s.file("shop/node_modules/a.js", 10, 30);
    s.file("api/Cargo.toml", 10, 30);
    s.file("api/target/a", 10, 30);
    assert_eq!(s.planned(&s.plan(r#","projectTypes":["rust"]"#, &[])), ["api/target"]);
}

#[test]
fn projects_changed_lately_are_left() {
    let s = Setup::new();
    s.file("fresh/package.json", 10, 30);
    s.file("fresh/src/new.js", 10, 2);
    s.file("fresh/node_modules/a.js", 10, 30);
    // A build made today doesn't count as working on the project.
    s.file("built/package.json", 10, 30);
    s.file("built/node_modules/a.js", 10, 0);
    // A commit does.
    s.file("committed/package.json", 10, 30);
    s.file("committed/node_modules/a.js", 10, 30);
    s.file("committed/.git/index", 10, 0);

    let plan = s.plan("", &[]);
    assert_eq!(s.planned(&plan), ["built/node_modules"]);
    let mut left: Vec<(String, String)> = plan
        .skipped
        .iter()
        .map(|item| (s.relative(item.path.as_ref().unwrap()), item.why.clone()))
        .collect();
    left.sort();
    assert_eq!(
        left,
        [
            (
                "committed".to_string(),
                "Changed today, so its build folders stay.".to_string()
            ),
            (
                "fresh".to_string(),
                "Changed 2 days ago, so its build folders stay.".to_string()
            ),
        ]
    );

    // "Only projects I haven't changed for 1 day" lets the fresh one go too, not the one committed today.
    let plan = s.plan("", &[Condition::ProjectNotChangedFor { days: 1 }]);
    assert_eq!(s.planned(&plan), ["built/node_modules", "fresh/node_modules"]);
}

#[test]
fn never_enters_git_links_or_build_folders() {
    let s = Setup::new();
    s.file("repo/.git/objects/package.json", 10, 30);
    s.file("repo/.git/objects/node_modules/a", 10, 30);
    s.file("shop/package.json", 10, 30);
    // A package inside node_modules has its own package.json and nested node_modules.
    s.file("shop/node_modules/dep/package.json", 10, 30);
    s.file("shop/node_modules/dep/node_modules/x.js", 10, 30);
    assert_eq!(s.planned(&s.plan("", &[])), ["shop/node_modules"]);
}

#[test]
fn a_missing_root_is_left_with_a_reason() {
    let s = Setup::new();
    let missing = s.root().join("not-there").display().to_string().replace('\\', "\\\\");
    let step: Step =
        serde_json::from_str(&format!(r#"{{"type":"cleanProjectFolders","roots":["{missing}"]}}"#)).unwrap();
    let stop = StopFlag::new();
    let never_touch = NeverTouch::empty();
    let plan = s.module.plan(&step, &context(&stop, &never_touch, &[])).unwrap();
    assert!(plan.items.is_empty());
    assert_eq!(plan.skipped[0].why, "This folder isn't there.");
}

#[test]
fn never_touch_wins() {
    let s = Setup::new();
    s.file("shop/package.json", 10, 30);
    s.file("shop/node_modules/a.js", 10, 30);
    s.file("api/Cargo.toml", 10, 30);
    s.file("api/target/a", 10, 30);
    let step = s.step("");
    let stop = StopFlag::new();
    let never_touch = NeverTouch::empty().listed(s.path("shop"));
    let plan = s.module.plan(&step, &context(&stop, &never_touch, &[])).unwrap();
    assert_eq!(s.planned(&plan), ["api/target"]);
    assert_eq!(s.relative(plan.skipped[0].path.as_ref().unwrap()), "shop/node_modules");
    assert_eq!(plan.skipped[0].why, "On your never-touch list.");
}

#[test]
fn deletes_the_planned_folders_and_nothing_else() {
    let s = Setup::new();
    s.file("shop/package.json", 10, 30);
    s.file("shop/src/app.js", 10, 30);
    s.file("shop/node_modules/a/index.js", 4000, 30);
    s.file("api/Cargo.toml", 10, 30);
    s.file("api/target/debug/x", 2000, 30);

    let plan = s.plan("", &[]);
    let outcomes = s.act(&plan);
    assert_eq!(outcomes.len(), 2);
    assert!(
        outcomes
            .iter()
            .all(|(_, outcome)| matches!(outcome, ItemOutcome::Done { .. }))
    );
    let freed: u64 = outcomes
        .iter()
        .map(|(_, outcome)| match outcome {
            ItemOutcome::Done { freed } => *freed,
            _ => 0,
        })
        .sum();
    assert_eq!(freed, 6000);
    assert!(!s.path("shop/node_modules").exists());
    assert!(!s.path("api/target").exists());
    assert!(s.path("shop/src/app.js").exists());
    assert!(s.path("shop/package.json").exists());
    assert!(s.path("api/Cargo.toml").exists());
    // Nothing is left behind under another name.
    let mut left: Vec<String> = fs::read_dir(s.path("shop"))
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    left.sort();
    assert_eq!(left, ["package.json", "src"]);
}

#[test]
fn a_free_name_is_found_to_delete_under() {
    let s = Setup::new();
    s.file("shop/node_modules/a.js", 10, 30);
    s.file("shop/node_modules.handyman-1/b.js", 10, 30);
    assert_eq!(
        s.relative(&parked_name(&s.path("shop/node_modules"))),
        "shop/node_modules.handyman-2"
    );
}

#[test]
fn a_project_worked_on_after_the_plan_is_left() {
    let s = Setup::new();
    s.file("shop/package.json", 10, 30);
    s.file("shop/node_modules/a.js", 10, 30);
    let plan = s.plan("", &[]);
    s.file("shop/.git/index", 10, 0);
    let outcomes = s.act(&plan);
    assert_eq!(
        outcomes,
        [(
            0,
            ItemOutcome::Skipped("The project changed after the preview, so it was left.".into())
        )]
    );
    assert!(s.path("shop/node_modules/a.js").exists());
}

#[test]
fn the_ready_made_task_uses_the_code_folders_found() {
    let s = Setup::new();
    let module = DevCleaning::with(Places {
        code_folders: vec![s.path("Projects")],
        cloud_roots: Vec::new(),
    });
    let recipe = &module.ready_made()[0];
    assert_eq!(recipe.builtin.as_deref(), Some("clean-project-folders"));
    assert!(!recipe.enabled);
    assert_eq!(
        recipe.conditions,
        [Condition::ProjectNotChangedFor { days: 14 }, Condition::PluggedIn]
    );
    let roots = recipe.steps[0].params["roots"].as_array().unwrap();
    assert_eq!(roots[0].as_str().unwrap(), s.path("Projects").display().to_string());
    assert_eq!(
        module.suggestions("cleanProjectFolders", "roots"),
        [s.path("Projects").display().to_string()]
    );
    assert!(module.suggestions("cleanProjectFolders", "projectTypes").is_empty());
}

#[test]
fn suggests_code_folders_that_are_there() {
    let s = Setup::new();
    fs::create_dir_all(s.path("home/source/repos")).unwrap();
    fs::create_dir_all(s.path("home/AndroidStudioProjects")).unwrap();
    fs::create_dir_all(s.path("drive/Projects")).unwrap();
    fs::create_dir_all(s.path("drive/music")).unwrap();
    let found = code_folders(Some(&s.path("home")), &[s.path("drive")]);
    let found: Vec<String> = found.iter().map(|path| s.relative(path)).collect();
    assert_eq!(
        found,
        ["home/source/repos", "home/AndroidStudioProjects", "drive/Projects"]
    );
}
