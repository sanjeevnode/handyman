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
        ..Places::default()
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

fn no_programs() -> Vec<Program> {
    Vec::new()
}

fn program(pid: u32, exe: &str) -> Program {
    Program {
        pid,
        exe: exe.into(),
        path: None,
        memory: 0,
    }
}

/// Plans and acts on one step with `module`, the way the engine does.
fn run_step(module: &DevCleaning, json: &str) -> (StepPlan, Vec<(usize, ItemOutcome)>) {
    let step: Step = serde_json::from_str(json).unwrap();
    module.check_step(&step).unwrap();
    let stop = StopFlag::new();
    let never_touch = NeverTouch::empty();
    let cx = context(&stop, &never_touch, &[]);
    let plan = module.plan(&step, &cx).unwrap();
    let mut outcomes = Vec::new();
    module
        .act(&step, &plan.items, &cx, &mut |index, outcome| {
            outcomes.push((index, outcome))
        })
        .unwrap();
    (plan, outcomes)
}

fn json_path(path: &Path) -> String {
    serde_json::to_string(&path.display().to_string()).unwrap()
}

mod gradle_cleanup {
    use super::*;
    use crate::gradle::{compare_versions, dist_version, wrapper_version};
    use std::cmp::Ordering;

    const HEX_OLD: &str = "0123456789abcdef0123456789abcdef";
    const HEX_NEW: &str = "fedcba9876543210fedcba9876543210";

    fn module(s: &Setup) -> DevCleaning {
        DevCleaning::with(Places {
            gradle_home: Some(s.path("gradle-home")),
            ..Places::default()
        })
        .with_programs(no_programs)
    }

    fn step(s: &Setup) -> String {
        format!(r#"{{"type":"gradleCleanup","roots":[{}]}}"#, json_path(&s.path("code")))
    }

    #[test]
    fn versions_read_and_sort_like_gradle_s() {
        assert_eq!(compare_versions("8.10", "8.9"), Ordering::Greater);
        assert_eq!(compare_versions("8.6-rc-1", "8.6"), Ordering::Less);
        assert_eq!(compare_versions("7.6.4", "7.6"), Ordering::Greater);
        assert_eq!(dist_version("gradle-8.5-bin"), Some("8.5"));
        assert_eq!(dist_version("gradle-8.6-rc-1-all"), Some("8.6-rc-1"));
        assert_eq!(dist_version("gradle-bin"), None);
        assert_eq!(
            wrapper_version(
                "distributionBase=GRADLE_USER_HOME\ndistributionUrl=https\\://services.gradle.org/distributions/gradle-8.5-bin.zip\n"
            ),
            Some("8.5".into())
        );
        assert_eq!(wrapper_version("distributionUrl=https\\://mirror/gradle.zip"), None);
    }

    #[test]
    fn old_versions_go_unless_a_project_uses_them_or_they_are_the_newest() {
        let s = Setup::new();
        for version in ["gradle-7.4-bin", "gradle-8.5-all", "gradle-8.9-bin"] {
            s.file(&format!("gradle-home/wrapper/dists/{version}/abc123/lib.jar"), 2000, 60);
        }
        s.file("gradle-home/caches/7.4/file-hashes.bin", 500, 60);
        s.file("gradle-home/caches/8.5/file-hashes.bin", 500, 60);
        s.file("gradle-home/caches/modules-2/files.bin", 500, 60);
        let wrapper = s.path("code/shop-app/gradle/wrapper/gradle-wrapper.properties");
        fs::create_dir_all(wrapper.parent().unwrap()).unwrap();
        fs::write(
            &wrapper,
            "distributionUrl=https\\://services.gradle.org/distributions/gradle-8.5-all.zip\n",
        )
        .unwrap();

        let (plan, outcomes) = run_step(&module(&s), &step(&s));
        assert_eq!(
            s.planned(&plan),
            ["gradle-home/caches/7.4", "gradle-home/wrapper/dists/gradle-7.4-bin"]
        );
        assert!(plan.items.iter().all(|item| item.group == "Old Gradle versions"));
        let reasons: Vec<&str> = plan.skipped.iter().map(|skipped| skipped.why.as_str()).collect();
        assert!(
            reasons.iter().any(|why| why.ends_with("shop-app uses Gradle 8.5.")),
            "{reasons:?}"
        );
        assert!(
            reasons.contains(&"Kept: Gradle 8.9 is the newest one here."),
            "{reasons:?}"
        );
        assert!(
            outcomes
                .iter()
                .all(|(_, outcome)| matches!(outcome, ItemOutcome::Done { .. }))
        );
        assert!(!s.path("gradle-home/wrapper/dists/gradle-7.4-bin").exists());
        assert!(!s.path("gradle-home/caches/7.4").exists());
        assert!(s.path("gradle-home/wrapper/dists/gradle-8.5-all").exists());
        assert!(s.path("gradle-home/wrapper/dists/gradle-8.9-bin").exists());
        assert!(s.path("gradle-home/caches/modules-2/files.bin").exists());
    }

    #[test]
    fn old_build_cache_entries_and_daemon_logs_go() {
        let s = Setup::new();
        let old_entry = s.file(&format!("gradle-home/caches/build-cache-1/{HEX_OLD}"), 3000, 40);
        let new_entry = s.file(&format!("gradle-home/caches/build-cache-1/{HEX_NEW}"), 3000, 1);
        let lock = s.file("gradle-home/caches/build-cache-1/build-cache-1.lock", 10, 40);
        let properties = s.file("gradle-home/caches/build-cache-1/gc.properties", 10, 40);
        let old_log = s.file("gradle-home/daemon/8.5/daemon-111.out.log", 700, 10);
        let new_log = s.file("gradle-home/daemon/8.5/daemon-222.out.log", 700, 1);
        let registry = s.file("gradle-home/daemon/8.5/registry.bin", 10, 10);

        let (plan, outcomes) = run_step(&module(&s), &step(&s));
        let shown: Vec<(&str, &str, u64)> = plan
            .items
            .iter()
            .map(|item| (item.group.as_str(), item.detail.as_deref().unwrap(), item.bytes))
            .collect();
        assert_eq!(
            shown,
            [
                ("Build cache", "1 entry older than 30 days", 3000),
                ("Daemon logs", "1 log older than 7 days", 700),
            ]
        );
        assert_eq!(
            outcomes,
            [
                (0, ItemOutcome::Done { freed: 3000 }),
                (1, ItemOutcome::Done { freed: 700 })
            ]
        );
        assert!(!old_entry.exists() && !old_log.exists());
        for kept in [new_entry, lock, properties, new_log, registry] {
            assert!(kept.exists(), "{}", kept.display());
        }
    }

    #[test]
    fn gradle_s_files_are_left_alone_while_android_studio_or_a_daemon_runs() {
        fn studio() -> Vec<Program> {
            vec![program(9, "studio64.exe")]
        }
        fn daemon() -> Vec<Program> {
            vec![program(4120, "java.exe")]
        }
        fn other_java() -> Vec<Program> {
            vec![program(77, "java.exe")]
        }
        let s = Setup::new();
        s.file("gradle-home/wrapper/dists/gradle-7.4-bin/a/lib.jar", 2000, 60);
        s.file("gradle-home/wrapper/dists/gradle-8.9-bin/a/lib.jar", 2000, 60);
        s.file("gradle-home/daemon/8.9/daemon-4120.out.log", 100, 1);
        fs::create_dir_all(s.path("code")).unwrap();

        for (running, why) in [
            (studio as fn() -> Vec<Program>, "Android Studio is open"),
            (daemon, "A Gradle daemon is running"),
        ] {
            let (plan, outcomes) = run_step(&module(&s).with_programs(running), &step(&s));
            assert!(plan.items.is_empty() && outcomes.is_empty());
            assert!(plan.skipped[0].why.starts_with(why), "{:?}", plan.skipped);
        }
        // Another Java program is no reason to wait.
        let (plan, _) = run_step(&module(&s).with_programs(other_java), &step(&s));
        assert_eq!(plan.items.len(), 1);
    }

    #[test]
    fn needs_project_folders() {
        assert_eq!(
            check(r#"{"type":"gradleCleanup","roots":[]}"#),
            Err("Pick at least one folder where your projects are, so the Gradle versions they use are kept.".into())
        );
        assert!(check(r#"{"type":"gradleCleanup","roots":["code"]}"#).is_err());
    }

    #[test]
    fn is_a_ready_made_task_using_the_code_folders_found() {
        let s = Setup::new();
        let module = DevCleaning::with(Places {
            code_folders: vec![s.path("Projects")],
            ..Places::default()
        });
        let made = module.ready_made();
        let gradle = made
            .iter()
            .find(|recipe| recipe.builtin.as_deref() == Some("gradle-cleanup"))
            .unwrap();
        assert!(!gradle.enabled);
        assert_eq!(gradle.steps[0].kind, "gradleCleanup");
        assert_eq!(
            gradle.steps[0].params["roots"][0].as_str().unwrap(),
            s.path("Projects").display().to_string()
        );
        assert!(module.check_step(&gradle.steps[0]).is_ok());
        assert!(
            made.iter()
                .any(|recipe| recipe.builtin.as_deref() == Some("clear-package-caches"))
        );
    }
}

mod package_caches {
    use super::*;
    use crate::caches::DART_WARNING;

    /// Stands in for a package manager: npm's command empties its cache, pip's fails.
    fn pretend_tool(program: &Path, args: &[&str], _limit: Duration) -> std::io::Result<bool> {
        let name = program.file_stem().unwrap().to_str().unwrap();
        let local = program.parent().unwrap().parent().unwrap().join("local");
        match (name, args) {
            ("npm", ["cache", "clean", "--force"]) => {
                fs::remove_dir_all(local.join("npm-cache/_cacache"))?;
                Ok(true)
            }
            _ => Ok(false),
        }
    }

    /// A program file of that name, as Windows or other systems name it.
    fn install(s: &Setup, windows: &str, other: &str) {
        let name = if cfg!(windows) { windows } else { other };
        s.file(&format!("bin/{name}"), 10, 0);
    }

    fn module(s: &Setup) -> DevCleaning {
        DevCleaning::with(Places {
            local_app_data: Some(s.path("local")),
            profile: Some(s.path("home")),
            cargo_home: Some(s.path("home/.cargo")),
            tool_folders: vec![s.path("empty-bin"), s.path("bin")],
            ..Places::default()
        })
        .with_run_tool(pretend_tool)
    }

    #[test]
    fn each_tool_clears_its_own_cache_and_says_what_went() {
        let s = Setup::new();
        install(&s, "npm.cmd", "npm");
        install(&s, "pip.exe", "pip");
        s.file("local/npm-cache/_cacache/content-v2/sha512/aa", 5000, 3);
        s.file("local/pip/cache/http/a", 100, 3);
        let (plan, outcomes) = run_step(
            &module(&s),
            r#"{"type":"clearPackageCaches","tools":["npm","yarn","pip"]}"#,
        );
        let shown: Vec<(&str, u64, &str)> = plan
            .items
            .iter()
            .map(|item| (item.group.as_str(), item.bytes, item.detail.as_deref().unwrap()))
            .collect();
        assert_eq!(
            shown,
            [
                ("npm", 5000, "npm cache clean --force"),
                ("pip", 100, "pip cache purge")
            ]
        );
        assert!(plan.items.iter().all(|item| item.change == Change::RunCommand));
        assert_eq!(
            plan.skipped[0].why,
            "Yarn isn't installed, so there's no cache to clear."
        );
        assert!(!plan.ask_first);
        assert_eq!(
            outcomes,
            [
                (0, ItemOutcome::Done { freed: 5000 }),
                (
                    1,
                    ItemOutcome::Failed("pip cache purge didn't finish well, or took longer than 10 minutes.".into())
                ),
            ]
        );
    }

    #[test]
    fn pnpm_shows_its_store_but_promises_nothing() {
        let s = Setup::new();
        install(&s, "pnpm.cmd", "pnpm");
        s.file("local/pnpm/store/v3/files/00/abc", 4000, 3);
        let step: Step = serde_json::from_str(r#"{"type":"clearPackageCaches","tools":["pnpm"]}"#).unwrap();
        let stop = StopFlag::new();
        let never_touch = NeverTouch::empty();
        let plan = module(&s).plan(&step, &context(&stop, &never_touch, &[])).unwrap();
        assert_eq!(plan.items[0].bytes, 0);
        assert!(
            plan.items[0]
                .detail
                .as_deref()
                .unwrap()
                .starts_with("pnpm store prune. Only packages no project uses go; the store holds 3.9 KB now.")
        );
    }

    #[test]
    fn dart_waits_for_a_look_every_time() {
        let s = Setup::new();
        install(&s, "dart.exe", "dart");
        s.file("local/Pub/Cache/hosted/pub.dev/http-1.2.0/lib/http.dart", 900, 3);
        let step: Step = serde_json::from_str(r#"{"type":"clearPackageCaches","tools":["dart"]}"#).unwrap();
        let stop = StopFlag::new();
        let never_touch = NeverTouch::empty();
        let plan = module(&s).plan(&step, &context(&stop, &never_touch, &[])).unwrap();
        assert!(plan.ask_first);
        assert_eq!(plan.warning.as_deref(), Some(DART_WARNING));
        assert_eq!(plan.items[0].group, "Dart and Flutter");
    }

    #[test]
    fn cargo_s_old_downloaded_crates_go() {
        let s = Setup::new();
        let index = "home/.cargo/registry/cache/index.crates.io-6f17d22bba15001f";
        let old = s.file(&format!("{index}/serde-1.0.200.crate"), 800, 40);
        let new = s.file(&format!("{index}/tokio-1.38.0.crate"), 800, 2);
        let other = s.file(&format!("{index}/.package-cache"), 10, 40);
        let (plan, outcomes) = run_step(&module(&s), r#"{"type":"clearPackageCaches","tools":["cargo"]}"#);
        assert_eq!(plan.items.len(), 1);
        assert_eq!(plan.items[0].group, "Cargo");
        assert_eq!(
            plan.items[0].detail.as_deref(),
            Some("1 downloaded crate older than 30 days. Cargo downloads them again when a project needs them.")
        );
        assert_eq!(outcomes, [(0, ItemOutcome::Done { freed: 800 })]);
        assert!(!old.exists() && new.exists() && other.exists());
    }

    #[test]
    fn needs_a_known_tool_and_sensible_days() {
        assert_eq!(
            check(r#"{"type":"clearPackageCaches","tools":[]}"#),
            Err("Turn on at least one package manager.".into())
        );
        assert!(check(r#"{"type":"clearPackageCaches","tools":["maven"]}"#).is_err());
        assert!(check(r#"{"type":"clearPackageCaches","tools":["cargo"],"cargoOlderThanDays":0}"#).is_err());
        assert!(check(r#"{"type":"clearPackageCaches","tools":["cargo"],"cargoOlderThanDays":60}"#).is_ok());
    }
}
