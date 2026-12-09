//! Close everything: apps with windows, then background programs on the user's list,
//! then developer tools, then VPNs, last because some apps need the network to save.
//! Also Close apps, which closes the apps a task names in the same polite way.

use std::path::{Path, PathBuf};
use std::time::Duration;

use handyman_module::{AppLists, Change, ItemOutcome, PlanItem, SkippedItem, StepPlan, Stuck, WorkContext};
use serde::Deserialize;

use crate::pc::{OpenApp, Pc, Program, env_folder};

pub const APPS: &str = "Apps";
pub const BACKGROUND: &str = "Background programs";
pub const DEV_TOOLS: &str = "Developer tools";
pub const VPN: &str = "VPN";

pub const WSL: &str = "WSL";
pub const DOCKER: &str = "Docker Desktop";
pub const DAEMONS: &str = "Gradle and Kotlin daemons";
pub const TAILSCALE: &str = "Tailscale";
pub const OPENVPN: &str = "OpenVPN";
pub const CISCO: &str = "Cisco Secure Client";

/// How long apps get to close before the user is asked about them, as the feature list says.
const APP_WAIT: Duration = Duration::from_secs(20);
/// How long background programs get before they are ended: the user listed them to close.
const BACKGROUND_WAIT: Duration = Duration::from_secs(10);

/// Programs Close everything never closes: Windows' own parts and security software.
/// Handyman itself is never in the list of open apps.
const NEVER: &[&str] = &[
    "lockapp.exe",
    "searchhost.exe",
    "shellexperiencehost.exe",
    "startmenuexperiencehost.exe",
    "textinputhost.exe",
    "msmpeng.exe",
    "securityhealthsystray.exe",
    "securityhealthservice.exe",
    "avastui.exe",
    "avgui.exe",
    "avp.exe",
    "avpui.exe",
    "bdagent.exe",
    "egui.exe",
    "mbam.exe",
    "mbamtray.exe",
    "mcuicnt.exe",
    "nortonui.exe",
    "sophosui.exe",
];

/// File Explorer: its folder windows close politely, but the program itself is Windows'
/// desktop and taskbar, so it is never ended.
const EXPLORER: &str = "explorer.exe";

/// Whether Close everything and Close apps leave this program alone whatever the lists
/// say: Windows' own parts, security software and File Explorer. `exe` is lowercase.
pub fn never_closed(exe: &str) -> bool {
    NEVER.contains(&exe) || exe == EXPLORER
}

/// The switches of a Close everything step.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Everything {
    #[serde(default = "yes")]
    pub wsl: bool,
    #[serde(default = "yes")]
    pub docker: bool,
    #[serde(default = "yes")]
    pub gradle: bool,
    #[serde(default = "yes")]
    pub vpns: bool,
}

fn yes() -> bool {
    true
}

impl Default for Everything {
    fn default() -> Self {
        Everything {
            wsl: true,
            docker: true,
            gradle: true,
            vpns: true,
        }
    }
}

/// "Slack", "slack" and "slack.exe" all name slack.exe; an app's own name, such as
/// "Google Chrome", works too.
pub fn names(wanted: &str, exe: &str, name: &str) -> bool {
    let wanted = wanted.trim().to_lowercase();
    if wanted.is_empty() {
        return false;
    }
    let bare = exe.trim_end_matches(".exe");
    wanted == exe || wanted == bare || wanted.trim_end_matches(".exe") == bare || wanted == name.to_lowercase()
}

fn listed(list: &[String], exe: &str, name: &str) -> bool {
    list.iter().any(|wanted| names(wanted, exe, name))
}

/// Where a program runs from, or just its file name when Windows won't say, as for
/// programs run as administrator. Either way, the file name finds it again.
fn place(path: &Option<PathBuf>, exe: &str) -> Option<PathBuf> {
    path.clone().or_else(|| Some(PathBuf::from(exe)))
}

/// The file name of a program's path, lowercase. Windows paths split on either slash.
fn exe_of(path: Option<&Path>) -> String {
    path.map(|path| path.to_string_lossy())
        .and_then(|path| path.rsplit(['\\', '/']).next().map(str::to_lowercase))
        .unwrap_or_default()
}

fn item(group: &str, path: Option<PathBuf>, name: &str) -> PlanItem {
    PlanItem {
        change: Change::CloseApp,
        path,
        to: None,
        group: group.into(),
        bytes: 0,
        modified: None,
        detail: Some(name.into()),
    }
}

/// The programs running from one file, by name, with their display name.
fn running<'a>(programs: &'a [Program], exe: &str) -> Vec<&'a Program> {
    programs.iter().filter(|program| program.exe == exe).collect()
}

fn system32(file: &str) -> PathBuf {
    env_folder("SystemRoot", r"C:\Windows").join("System32").join(file)
}

fn docker_cli() -> PathBuf {
    env_folder("ProgramFiles", r"C:\Program Files").join(r"Docker\Docker\resources\bin\docker.exe")
}

fn powershell() -> PathBuf {
    system32(r"WindowsPowerShell\v1.0\powershell.exe")
}

fn tailscale() -> PathBuf {
    env_folder("ProgramFiles", r"C:\Program Files").join(r"Tailscale\tailscale.exe")
}

fn openvpn_gui() -> PathBuf {
    env_folder("ProgramFiles", r"C:\Program Files").join(r"OpenVPN\bin\openvpn-gui.exe")
}

fn cisco_cli(pc: &dyn Pc) -> Option<PathBuf> {
    let x86 = env_folder("ProgramFiles(x86)", r"C:\Program Files (x86)");
    [
        x86.join(r"Cisco\Cisco Secure Client\vpncli.exe"),
        x86.join(r"Cisco\Cisco AnyConnect Secure Mobility Client\vpncli.exe"),
    ]
    .into_iter()
    .find(|path| pc.exists(path))
}

/// The open apps Close everything would close, and those it leaves.
fn apps_to_close(pc: &dyn Pc, lists: &AppLists) -> (Vec<OpenApp>, Vec<SkippedItem>) {
    let mut close = Vec::new();
    let mut leave = Vec::new();
    for app in pc.open_apps() {
        if NEVER.contains(&app.exe.as_str()) {
            continue;
        }
        if listed(&lists.never_close, &app.exe, &app.name) {
            leave.push(SkippedItem {
                path: app.path.clone(),
                why: format!("{} is on your never-close list.", app.name),
            });
            continue;
        }
        close.push(app);
    }
    (close, leave)
}

/// What Close everything would close right now.
pub fn plan_everything(pc: &dyn Pc, switches: &Everything, lists: &AppLists) -> StepPlan {
    let (apps, skipped) = apps_to_close(pc, lists);
    let mut items: Vec<PlanItem> = apps
        .iter()
        .map(|app| item(APPS, place(&app.path, &app.exe), &app.name))
        .collect();

    let programs = pc.programs();
    let mut seen: Vec<&str> = apps.iter().map(|app| app.exe.as_str()).collect();
    for wanted in &lists.also_close {
        for program in &programs {
            let exe = program.exe.as_str();
            if seen.contains(&exe) || NEVER.contains(&exe) || exe == EXPLORER || !names(wanted, exe, "") {
                continue;
            }
            seen.push(exe);
            let name = program
                .path
                .as_deref()
                .and_then(|path| pc.program_name(path))
                .unwrap_or_else(|| exe.trim_end_matches(".exe").to_string());
            items.push(item(BACKGROUND, place(&program.path, exe), &name));
        }
    }

    let is_running = |exe: &str| programs.iter().any(|program| program.exe == exe);
    if switches.wsl && programs.iter().any(|program| program.exe.starts_with("vmmem")) {
        items.push(item(DEV_TOOLS, Some(system32("wsl.exe")), WSL));
    }
    if switches.docker && is_running("docker desktop.exe") {
        items.push(item(DEV_TOOLS, Some(docker_cli()), DOCKER));
    }
    if switches.gradle && is_running("java.exe") {
        items.push(item(DEV_TOOLS, Some(powershell()), DAEMONS));
    }

    if switches.vpns {
        for name in pc.vpn_connections() {
            items.push(item(VPN, None, &name));
        }
        if is_running("tailscale-ipn.exe") && pc.exists(&tailscale()) {
            items.push(item(VPN, Some(tailscale()), TAILSCALE));
        }
        if is_running("openvpn-gui.exe") && pc.exists(&openvpn_gui()) {
            items.push(item(VPN, Some(openvpn_gui()), OPENVPN));
        }
        if (is_running("vpnui.exe") || is_running("csc_ui.exe"))
            && let Some(cli) = cisco_cli(pc)
        {
            items.push(item(VPN, Some(cli), CISCO));
        }
    }

    StepPlan {
        items,
        skipped,
        ..StepPlan::default()
    }
}

/// What Close apps would close: the open apps and running programs the step names.
pub fn plan_apps(pc: &dyn Pc, wanted: &[String], lists: &AppLists) -> StepPlan {
    let (apps, _) = apps_to_close(pc, &AppLists::default());
    let programs = pc.programs();
    let mut items = Vec::new();
    let mut skipped = Vec::new();
    for name in wanted.iter().filter(|name| !name.trim().is_empty()) {
        if let Some(app) = apps.iter().find(|app| names(name, &app.exe, &app.name)) {
            if listed(&lists.never_close, &app.exe, &app.name) {
                skipped.push(SkippedItem {
                    path: app.path.clone(),
                    why: format!("{} is on your never-close list.", app.name),
                });
            } else if !items
                .iter()
                .any(|known: &PlanItem| known.detail.as_deref() == Some(&app.name))
            {
                items.push(item(APPS, place(&app.path, &app.exe), &app.name));
            }
        } else if let Some(program) = programs.iter().find(|program| {
            names(name, &program.exe, "") && !NEVER.contains(&program.exe.as_str()) && program.exe != EXPLORER
        }) {
            items.push(item(BACKGROUND, place(&program.path, &program.exe), name.trim()));
        } else {
            skipped.push(SkippedItem {
                path: None,
                why: format!("{} isn't running.", name.trim()),
            });
        }
    }
    StepPlan {
        items,
        skipped,
        ..StepPlan::default()
    }
}

/// Closes what the plan lists, group by group. Returns early, with the stop flag set, when
/// the user picks Cancel for apps that won't close: a shut down after this doesn't happen.
pub fn act(
    pc: &dyn Pc,
    items: &[PlanItem],
    cx: &WorkContext<'_>,
    report: &mut dyn FnMut(usize, ItemOutcome),
) -> Result<(), String> {
    let in_group = |group: &str| -> Vec<usize> {
        items
            .iter()
            .enumerate()
            .filter(|(_, item)| item.group == group)
            .map(|(index, _)| index)
            .collect()
    };

    let apps = in_group(APPS);
    if !apps.is_empty() {
        cx.prompt.progress("Closing apps…");
        if !close_apps(pc, items, &apps, cx, report) {
            cx.stop.stop();
            return Ok(());
        }
    }
    for (group, words) in [
        (BACKGROUND, "Closing background programs…"),
        (DEV_TOOLS, "Stopping developer tools…"),
        (VPN, "Disconnecting VPN…"),
    ] {
        let indexes = in_group(group);
        if indexes.is_empty() {
            continue;
        }
        cx.prompt.progress(words);
        for index in indexes {
            if cx.stop.is_stopped() {
                return Ok(());
            }
            let outcome = match group {
                BACKGROUND => close_program(pc, &items[index]),
                DEV_TOOLS => stop_tool(pc, &items[index]),
                _ => disconnect(pc, &items[index]),
            };
            report(index, outcome);
        }
    }
    Ok(())
}

/// One app being closed: its plan item and its windows now.
struct Closing {
    index: usize,
    name: String,
    exe: String,
    windows: Vec<isize>,
    pids: Vec<u32>,
}

/// Asks the apps to close and waits. Returns false if the user picked Cancel.
fn close_apps(
    pc: &dyn Pc,
    items: &[PlanItem],
    indexes: &[usize],
    cx: &WorkContext<'_>,
    report: &mut dyn FnMut(usize, ItemOutcome),
) -> bool {
    let open = pc.open_apps();
    let mut closing = Vec::new();
    for &index in indexes {
        let item = &items[index];
        let name = item.detail.clone().unwrap_or_default();
        let exe = exe_of(item.path.as_deref());
        // Store apps share one program, so they are found by name.
        match open.iter().find(|app| {
            app.exe == exe && (app.name == name || !open.iter().any(|other| other.exe == exe && other.name == name))
        }) {
            Some(app) => closing.push(Closing {
                index,
                name: app.name.clone(),
                exe: app.exe.clone(),
                windows: app.windows.clone(),
                pids: app.pids.clone(),
            }),
            None => report(index, ItemOutcome::Skipped("It was already closed.".into())),
        }
    }
    let windows: Vec<isize> = closing.iter().flat_map(|app| app.windows.iter().copied()).collect();
    pc.ask_to_close(&windows);

    loop {
        wait_for_windows(pc, &mut closing, APP_WAIT, cx, report);
        if closing.is_empty() {
            return true;
        }
        if cx.stop.is_stopped() {
            return true;
        }
        let names: Vec<String> = closing.iter().map(|app| app.name.clone()).collect();
        match cx.prompt.stuck(&names) {
            Stuck::Wait => continue,
            Stuck::ForceClose => {
                for app in closing.drain(..) {
                    report(app.index, force(pc, &app));
                }
                return true;
            }
            Stuck::Cancel => {
                for app in closing.drain(..) {
                    report(app.index, ItemOutcome::Skipped("You chose to leave it open.".into()));
                }
                return false;
            }
            Stuck::Leave => {
                for app in closing.drain(..) {
                    report(
                        app.index,
                        ItemOutcome::Skipped("It didn't close. It may have unsaved work, so it was left open.".into()),
                    );
                }
                return true;
            }
        }
    }
}

/// Waits up to `limit` for the apps' windows to close, reporting each app as it does.
fn wait_for_windows(
    pc: &dyn Pc,
    closing: &mut Vec<Closing>,
    limit: Duration,
    cx: &WorkContext<'_>,
    report: &mut dyn FnMut(usize, ItemOutcome),
) {
    let ticks = (limit.as_millis() / pc.tick().as_millis().max(1)).max(1);
    for _ in 0..ticks {
        closing.retain_mut(|app| {
            app.windows = pc.still_open(&app.windows);
            if app.windows.is_empty() {
                report(app.index, ItemOutcome::Done { freed: 0 });
                false
            } else {
                true
            }
        });
        if closing.is_empty() || cx.stop.is_stopped() {
            return;
        }
        std::thread::sleep(pc.tick());
    }
}

fn force(pc: &dyn Pc, app: &Closing) -> ItemOutcome {
    if app.exe == EXPLORER {
        return ItemOutcome::Skipped("File Explorer windows are never forced closed.".into());
    }
    for &pid in &app.pids {
        if let Err(error) = pc.force_close(pid)
            && pc.is_running(pid)
        {
            return ItemOutcome::Failed(format!("Windows wouldn't end {}: {error}", app.name));
        }
    }
    ItemOutcome::Done { freed: 0 }
}

/// A background program on the user's list: asked to close, then ended if it hasn't.
fn close_program(pc: &dyn Pc, item: &PlanItem) -> ItemOutcome {
    let exe = exe_of(item.path.as_deref());
    let name = item.detail.clone().unwrap_or_else(|| exe.clone());
    let programs = pc.programs();
    let pids: Vec<u32> = running(&programs, &exe).iter().map(|program| program.pid).collect();
    if pids.is_empty() {
        return ItemOutcome::Skipped("It was already closed.".into());
    }
    for &pid in &pids {
        pc.ask_program_to_close(pid);
    }
    let ticks = (BACKGROUND_WAIT.as_millis() / pc.tick().as_millis().max(1)).max(1);
    for _ in 0..ticks {
        if !pids.iter().any(|&pid| pc.is_running(pid)) {
            return ItemOutcome::Done { freed: 0 };
        }
        std::thread::sleep(pc.tick());
    }
    for &pid in pids.iter().filter(|&&pid| pc.is_running(pid)) {
        if let Err(error) = pc.force_close(pid)
            && pc.is_running(pid)
        {
            return ItemOutcome::Failed(format!("Windows wouldn't end {name}: {error}"));
        }
    }
    ItemOutcome::Done { freed: 0 }
}

/// Stops WSL, Docker Desktop or the Gradle and Kotlin daemons with their own commands.
fn stop_tool(pc: &dyn Pc, item: &PlanItem) -> ItemOutcome {
    let Some(program) = item.path.as_deref() else {
        return ItemOutcome::Skipped("Handyman doesn't know how to stop it.".into());
    };
    let (args, limit, gave_up): (&[&str], u64, &str) = match item.detail.as_deref() {
        Some(WSL) => (
            &["--shutdown"],
            60,
            "WSL didn't stop in time. Run wsl --shutdown yourself.",
        ),
        Some(DOCKER) => (
            &["desktop", "stop"],
            120,
            "Docker Desktop didn't stop. Quit it from its icon in the tray.",
        ),
        Some(DAEMONS) => (
            &[
                "-NoProfile",
                "-NonInteractive",
                "-Command",
                "Get-CimInstance Win32_Process -Filter \"Name='java.exe'\" | \
                 Where-Object { $_.CommandLine -match 'GradleDaemon|KotlinCompileDaemon' } | \
                 ForEach-Object { Stop-Process -Id $_.ProcessId -Force }",
            ],
            60,
            "The Gradle and Kotlin daemons didn't stop. Run gradlew --stop in a project.",
        ),
        _ => return ItemOutcome::Skipped("Handyman doesn't know how to stop it.".into()),
    };
    match pc.run(program, args, Duration::from_secs(limit)) {
        Ok(true) => ItemOutcome::Done { freed: 0 },
        Ok(false) => ItemOutcome::Skipped(gave_up.into()),
        Err(error) => ItemOutcome::Failed(format!("{} couldn't be started: {error}", program.display())),
    }
}

/// Disconnects a VPN: Windows' own connections directly, VPN apps with their own command.
fn disconnect(pc: &dyn Pc, item: &PlanItem) -> ItemOutcome {
    let name = item.detail.clone().unwrap_or_default();
    let Some(program) = item.path.as_deref() else {
        return if pc.disconnect_vpn(&name) {
            ItemOutcome::Done { freed: 0 }
        } else {
            ItemOutcome::Skipped("It was already disconnected.".into())
        };
    };
    let args: &[&str] = match name.as_str() {
        TAILSCALE => &["down"],
        OPENVPN => &["--command", "disconnect_all"],
        CISCO => &["disconnect"],
        _ => return ItemOutcome::Skipped("Handyman doesn't know how to disconnect it.".into()),
    };
    match pc.run(program, args, Duration::from_secs(30)) {
        Ok(true) => ItemOutcome::Done { freed: 0 },
        Ok(false) => ItemOutcome::Skipped(format!(
            "{name} didn't say it disconnected. Check it in its own window."
        )),
        Err(error) => ItemOutcome::Failed(format!("{} couldn't be started: {error}", program.display())),
    }
}
