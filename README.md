# Handyman

A free, open-source Windows app that keeps your PC tidy from the system tray. It clears junk files and old build folders, sorts your folders, closes everything when you stop for the day, shuts down on a shortcut, and helps with SSH. Every task is **When → If → Do**, and it runs in the background with the window closed.

![Handyman's Home screen: free space on drive C, space freed in each of the last 8 weeks, the power buttons, and what runs next](docs/screenshots/home.png)

## What it does

- **Tasks that run by themselves.** When: on a schedule, at sign-in, when a new file lands in a folder, or on a keyboard shortcut that works with the window closed. If: plugged in, idle for a while, a drive low on space and more. Do: one or more steps. Ready-made tasks cover the usual chores, and the first-run setup turns on the ones you pick. Missed scheduled runs catch up, and a run that starts on its own ends with a short notification.
- **Cleaning:** your Temp folder, Windows' own Temp folder (after Windows asks for administrator rights), the Recycle Bin, old screenshots and old Downloads.
- **Developer cleaning:** build folders of projects you haven't touched for a while, old Gradle versions and caches, and package manager caches.
- **Organising:** sort Downloads, the Desktop and any folder by type, and screenshots by month, as files arrive if you like. Moves can be undone from Activity.
- **Power and apps:** Close everything closes your apps the polite way, like clicking their X, on every virtual desktop, then the background programs on your list and developer tools (WSL, Docker Desktop, Gradle daemons), and turns off VPNs last. Shut down, restart, sleep, hibernate, lock and sign out, with a shutdown timer, a quick menu and Free up memory. Anything that ends your work asks first.
- **SSH helpers:** set up your GitHub SSH key, and add servers from a `.pem` file so you can connect by a short name.
- **Your own tasks**, built from the same parts, including running a command. Export a task as a small file and import it on another PC, or back up every task and setting at once.
- **Desktop and Start menu icons** for any task, which you can pin.
- **Activity:** what ran, what started it, and every item done, skipped or failed, with the reason.

### Safe by default

- Windows' own folders, Program Files, the top of a drive and your user folder itself are never touched, and neither is anything on your own **Never touch** list.
- Your own files, such as screenshots and Downloads, go to the Recycle Bin.
- Files changed in the last 2 minutes, or still downloading, are left. OneDrive files that are only in the cloud are left too.
- Shortcuts and links are removed as links; Handyman never follows them into another folder.
- A run that would remove much more than usual waits for you to check it first.
- Apps are never force-closed without asking. Windows' own parts and security software are never closed.

## Screenshots

The screenshots show sample data.

<table>
  <tr>
    <td width="50%"><img src="docs/screenshots/tasks.png" alt="Tasks: the ready-made tasks, each with when it runs, what it does, its last run and an on/off switch"></td>
    <td width="50%"><img src="docs/screenshots/task.png" alt="The Close everything task, with its keyboard shortcut"></td>
  </tr>
  <tr>
    <td>Tasks, each with when it runs and how its last run went</td>
    <td>A task: when it runs, its keyboard shortcut and its icons</td>
  </tr>
  <tr>
    <td><img src="docs/screenshots/activity.png" alt="Activity: runs grouped by day, with what each one did and the space it freed"></td>
    <td><img src="docs/screenshots/settings.png" alt="Settings: start with Windows, notifications, how long to keep Activity, and keyboard shortcuts"></td>
  </tr>
  <tr>
    <td>Activity: what ran, what started it and what changed</td>
    <td>Settings and keyboard shortcuts</td>
  </tr>
  <tr>
    <td><img src="docs/screenshots/confirm.png" alt="The Shut down box, with Close everything first and Clean up files first ticked"></td>
    <td><img src="docs/screenshots/quick-menu.png" alt="The quick menu, listing Shut down, Restart, Sign out, Sleep, Lock, Close everything and Shutdown timer with their shortcuts"></td>
  </tr>
  <tr>
    <td>Anything that ends your work asks first</td>
    <td>The quick menu opens on a shortcut, with the main window closed</td>
  </tr>
</table>

## Download

Get the newest version from the [latest release](https://github.com/sanjeevnode/handyman/releases/latest), in one of two forms. Each has its SHA-256 checksum next to it. Older versions are under [Releases](https://github.com/sanjeevnode/handyman/releases). Windows 10 and 11.

- **Installer:** `Handyman-<version>-setup.exe`. It installs for your user only, so it doesn't ask for admin rights, and keeps its data in your AppData folder.
- **Portable:** `Handyman-<version>-portable.zip`, with nothing to install. Unzip it into a folder of its own and run `Handyman.exe`. While `Portable.txt` is next to it, Handyman keeps all its data in a `Data` folder beside it, so the folder can be moved or deleted whole. `Portable.txt` says how.

Handyman's installers are signed through the [SignPath Foundation](https://signpath.org/) (see the code signing policy below). Signing is being set up: until the first signed release, Windows SmartScreen may warn you about the installer. Choose **More info**, then **Run anyway**.

## Code signing policy

Free code signing provided by [SignPath.io](https://about.signpath.io/), certificate by [SignPath Foundation](https://signpath.org/).

- **Committers and reviewers:** [sanjeevnode](https://github.com/sanjeevnode)
- **Approvers:** [sanjeevnode](https://github.com/sanjeevnode)

Only installers built from this repository's own source by its GitHub Actions workflow are signed, and every signed release is approved by hand.

## Privacy

This program will not transfer any information to other networked systems unless specifically requested by the user or the person installing or operating it.

- Your tasks, settings and activity stay in a database on your PC (`handyman.db` in your app data folder, or in the portable copy's `Data` folder). There is no account, no telemetry and no cloud service.
- The update check is off unless you turn it on, in setup or in Settings. Then, once a day, it asks GitHub for the version number of the latest release.
- The SSH helpers connect to a server only when you ask, to read its key or to test the connection, and open GitHub's "add SSH key" page in your browser when you ask.
- A task that runs a command you wrote does whatever that command does.
- Export diagnostics saves a file on your PC. Nothing is sent anywhere.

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
  ops/           delete for good, the Recycle Bin, moving files
  safety/        never-touch, the big-change check, recent, partial and cloud files
  scan/          folder sizes and the newest change in a folder
  store/         SQLite: tasks, runs, activity, undo, settings
  win/           small, safe wrappers around Windows APIs
modules/         one crate per feature area
  cleaning/      Temp, Recycle Bin, old screenshots and Downloads
  dev-cleaning/  project build folders, Gradle, package caches
  organising/    sorting Downloads, Desktop and any folder
  power/         shut down, close everything, VPNs
  shortcuts/     global shortcuts, quick menu, confirmation box
  ssh/           GitHub key and servers from PEM files
  custom/        build your own task, run a command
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
