# Handyman

A small Windows app that keeps your PC tidy: it cleans junk files, clears old project build folders, sorts Downloads, closes everything and shuts down on a shortcut, and helps with SSH. Every task is **When → If → Do**, and anything that deletes shows you a preview first.

**Status:** Phase 2, cleaning. Tasks run on a schedule, when Windows starts or on a keyboard shortcut, and the four cleaning actions work. Developer cleaning (old project build folders) comes next, in phase 3.

## What works in this build

- **Tasks.** Each task is When (a schedule, when Windows starts, or a keyboard shortcut) → If (plugged in, idle for N minutes, a drive low on space) → Do (one or more steps). Missed scheduled runs catch up. **Run now** works for any task.
- **Keyboard shortcuts for tasks.** In a task, pick **With a keyboard shortcut**, press **Record** and then the keys, such as Ctrl+Alt+1 (or type them). The shortcut works anywhere while Handyman is in the tray, even with the window closed. A task that needs a look first opens its preview; otherwise a notification says what it did. If another app already has those keys, the task says so.
- **A preview before anything is deleted.** The first run of a task that deletes or moves files stops and shows the list, biggest first. Untick anything to keep it. Approve once and later runs go ahead by themselves.
- **Cleaning:**
  - **Clear Temp folder:** deletes files in your Temp folder that are older than 2 days (you can change it). Files still in use are left, with the app that has them open.
  - **Empty Recycle Bin:** everything, or only what was deleted more than N days ago.
  - **Clear old screenshots:** sends screenshots older than 30 days from Pictures\Screenshots (and any folders you add) to the Recycle Bin. Only files with a screenshot's own name are touched, so a screenshot you renamed stays.
  - **Clear old Downloads:** sends installers, archives, disk images and torrents older than 30 days to the Recycle Bin. You pick which kinds.
- **Safety rules, always on:**
  - Windows' own folders, Program Files, the top of a drive and your user folder itself are never touched.
  - Your own **Never touch** list is in Settings, and each item in a preview has a **Never touch** button.
  - Files changed in the last 2 minutes, or still downloading, are left.
  - OneDrive files that are only in the cloud are left. A warning shows when screenshots or Downloads are in OneDrive, because the Recycle Bin there deletes them on your other devices too.
  - Shortcuts and links are removed as links; Handyman never follows them into another folder.
  - A run that would remove over 20 GB, or five times more than last time, waits for you to look first, even if you approved the task.
  - Anything picked for the preview is checked again just before it is deleted, and left if it changed.
- **Activity:** what ran, what started it, and every item done, skipped or failed, with the reason.
- **Tray icon.** Closing the window keeps Handyman running in the tray. Quit is in the tray menu.
- **Start with Windows** (off by default; turn it on in Settings). It then starts quietly in the tray.
- **One copy at a time.** Opening Handyman again just shows the window.
- **Local database** (`handyman.db` in your app data folder). Nothing leaves your PC.
- **Seven modules** you can turn on or off in Settings. Turning one off hides its screens and pauses tasks that use it.

## Try a test build

- **The newest version:** [latest release](https://github.com/sanjeevnode/handyman/releases/latest). Every push to `main` makes a new one, so this is always what `main` holds.
- **An older version:** see [Releases](https://github.com/sanjeevnode/handyman/releases).
- **Any branch:** open its run under **Actions** and download **handyman-setup**.

The installer is unsigned for now, so Windows SmartScreen may warn you: choose **More info → Run anyway**.

## Build it yourself (Windows)

You need:

- Windows 10 or 11 (WebView2 is already there)
- [Node.js](https://nodejs.org) 22 or newer
- [Rust](https://rustup.rs) (stable, the default MSVC toolchain)
- Visual Studio Build Tools with **Desktop development with C++**

Then:

```bash
npm install
```

```bash
npm run dev
```

`npm run dev` opens the app with live reload. `npm run build` makes the installer in `target/release/bundle/nsis/`.

To check your changes the way CI does:

```bash
npm run ui:build
```

```bash
cargo fmt --all --check
```

```bash
cargo clippy --workspace --all-targets -- -D warnings
```

```bash
cargo test --workspace
```

You can also work on the screens in a normal browser with `npm run ui:dev` (http://localhost:1420). There they talk to a stand-in with a few sample tasks (`ui/src/lib/browser.ts`), and things that need the app, like Start with Windows, are turned off.

## CI and releases

One workflow, **Test, build and release** (`.github/workflows/pipeline.yml`), runs in three stages. Each stage starts only when the one before has passed.

1. **Test:** on Linux, the UI build, formatting, clippy and tests; on Windows, clippy and the tests that use the real Recycle Bin, junctions and files in use. The two run side by side.
2. **Build:** the Windows installer. Every run keeps it as the **handyman-setup** download.
3. **Release** (only on `main`): tags the commit `v<version>` and publishes `Handyman-<version>-setup.exe` and its SHA-256 as the latest release.

Branches and pull requests run Test and Build. Every push to `main` runs all three and gets a new version, so nothing is bumped by hand:

- The next version is one patch past the last `v` tag: after `v0.2.1` comes `0.2.2`.
- To start a new minor or major version, set it in `Cargo.toml` (`[workspace.package]`), `app/tauri.conf.json` and `ui/package.json`, for example `0.3.0`, and merge to `main`. That push releases `0.3.0`, and the next one `0.3.1`.
- CI writes the version into those files only for the build. It never commits it, so the files keep the base version. `scripts/next-version.sh` works out the version and `scripts/set-version.mjs` writes it.
- Runs on `main` go one at a time, so two releases never get the same version. A newer push to any other branch cancels its older run.

## How the code is laid out

Handyman is built from **modules**. Each feature area is one module, and every module has the same shape: a Rust crate in `modules/` that lists the task actions it owns and checks their settings, and a folder in `ui/src/modules/` that adds its screens. Modules plug into a shared core and never into each other. Each one can be turned off in **Settings → Modules**: its screens and shortcuts hide, and tasks that use it pause.

```
crates/          the shared core, always on
  module/        the contract every module fills in (check, plan, act), and the registry
  tasks/         When → If → Do recipes (steps name an action a module owns)
  engine/        runs tasks: conditions, plan, preview, act, activity log
  scheduler/     when schedules are due, and catching up on missed runs
  ops/           delete for good, the Recycle Bin (move and power come later)
  safety/        never-touch, the big-change check, recent, partial and cloud files
  scan/          folder sizes (project detection comes in phase 3)
  store/         SQLite: tasks, runs, activity, undo, settings
  win/           small, safe wrappers around Windows APIs
modules/         one crate per feature area
  cleaning/      Temp, Recycle Bin, old screenshots and Downloads   (works)
  dev-cleaning/  project build folders, Gradle, package caches     (phase 3)
  organising/    sorting Downloads, Desktop and any folder          (phase 4)
  power/         shut down, close everything, timer, free up memory (phase 5)
  shortcuts/     global shortcuts, quick menu, confirmation box     (phase 5)
  ssh/           GitHub key and servers from PEM files              (phase 6)
  custom/        build your own task, run a command                 (phase 7)
  all/           the list of modules in this build
app/             the Tauri app: tray, window, commands
ui/              the React interface
  src/modules/   each module's screens, plus the list of modules
```

### Adding a module

1. Make `modules/<id>/` with a crate that implements `handyman_module::Module`: its name card, its actions, a check for each action's settings, and `plan` (look, change nothing) and `act` (change what the plan lists, item by item), with tests.
2. Add it to the workspace dependencies in `Cargo.toml` and one line in `modules/all/src/lib.rs`. The tests there make sure no two modules claim the same action.
3. Make `ui/src/modules/<id>/index.ts` with its screens (or none) and how the task editor shows each action (its settings fields and a plain-words phrase), and add it to `ui/src/modules/index.ts`.

That's all. The core, the side menu, the task editor and Settings pick it up from the lists.

### How a task runs

The clock in `app/` asks the engine every half minute which scheduled tasks are due; startup tasks run when Windows starts Handyman at sign-in. One worker runs tasks one at a time. For each run the engine checks the task's modules are on and its conditions are met, asks each step's module for a plan, and stops for a preview the first time a task would delete or move anything (or for a yes, before a shut down). Approving a preview acts on exactly what it listed, less anything unticked. Every item done, skipped or failed goes in the activity log.

## Design and plans

The feature list, architecture, build plan and design system are in the `Handyman` folder of the [project-docs](https://github.com/sanjeevnode/project-docs) repository. The design tokens live in `ui/src/index.css`.

## Licence

[MIT](LICENSE)
