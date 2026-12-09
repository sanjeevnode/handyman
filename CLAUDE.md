# Handyman: notes for working in this repo

Handyman is a Windows tray app for PC chores. Plans and the design system are in the `Handyman` folder of the `sanjeevnode/project-docs` repo; read them before adding a feature.

## Rules

- **Everything is a module.** A feature area lives in `modules/<id>` (Rust) and `ui/src/modules/<id>` (screens). Modules depend on the core in `crates/`, never on each other or on Tauri. The README says how to add one.
- **A module owns its action types.** Recipes name them in `do` steps; only the owning module reads their settings. Never add module-specific actions to `crates/tasks`.
- **Core crates never depend on Tauri.** Logic goes in `crates/*` and `modules/*` and gets tests. `app/` only wires it up: tray, windows, commands.
- **`unsafe` lives only in `crates/win`,** behind safe functions with a `// SAFETY:` note. Other crates call those.
- **Plan before act.** A module's `plan` changes nothing; `act` changes only the items in the plan it is given, checks each again first, and checks the Stop flag between items. Safety rules belong in `plan`, so the preview shows what will be left alone and why.
- **Database migrations are append-only.** Add a new entry to `MIGRATIONS` in `crates/store`; never edit one that has shipped.
- **Anything that deletes or moves files** plans first, passes the safety checks, shows a preview on its first run, and records what it did for the activity log and undo.
- **Use the safety crate, don't copy it.** `WorkContext.never_touch` checks a path at plan and again at act; `handyman_safety` has the recent, partial-download and cloud-file checks. Delete through `handyman_ops::delete_forever` (Temp, build folders) or `RecycleBin::send` (the user's own files), never `std::fs::remove_*` directly.
- **Tests that age files** use `handyman_safety::backdate`, because Windows counts a file's created time too.
- **When a phase is done,** raise `BUILT_PHASE` in `ui/src/modules/index.ts` and update the README status.
- **Commands return readable errors** (`Result<T, String>` with a sentence a person can act on).

## The look

- One dark theme, no light mode. Use the tokens in `ui/src/index.css` (`bg-page`, `bg-card`, `text-muted`, `bg-action`, `text-action-text`, and so on). Never add a new hue.
- Plum (`brand`) is for the logo and the selected item. Teal (`action`) is for main buttons and things that are on. Amber (`warn`) is for warnings, Brick (`danger`) for errors and deleting.
- Corners are cut at the top-left and bottom-right: `cut-sm` (4px: small parts), `cut-md` (6px: buttons, text boxes, notes) and `cut-lg` (10px: cards, dialogs). Radios stay round (`round` class).
- Words are plain and short: "Clean up files", "Close everything", "Free up memory". Say what will happen and what was skipped.

## Before pushing

Run the four checks in the README: UI build, `cargo fmt --check`, clippy with `-D warnings`, and `cargo test --workspace`. CI runs the same, plus a Windows installer build.

**Versions are automatic.** Every push to `main` is released as the next patch version (see the README's CI section). Don't bump the version for a normal change; set a new base version in `Cargo.toml`, `app/tauri.conf.json` and `ui/package.json` only to start a new minor or major version.
