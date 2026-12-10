use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use handyman_module::{AppLists, NeverTouch, Prompt, StopFlag, Stuck, Unseen};

use super::*;
use crate::close::{APPS, BACKGROUND, DEV_TOOLS, VPN};
use crate::pc::NetworkAdapter;
use crate::vpn::{NETSKOPE, NETSKOPE_OFF, client_status};

/// A pretend PC. Every change is written to `log`, so tests can check the order.
#[derive(Default)]
struct FakePc {
    apps: Vec<OpenApp>,
    programs: Vec<Program>,
    /// Windows that ignore a polite close, as with a "Save changes?" box.
    stubborn_windows: Vec<isize>,
    /// Programs that ignore a polite close.
    stubborn_programs: Vec<u32>,
    vpns: Vec<String>,
    adapters: Mutex<Vec<NetworkAdapter>>,
    /// Adapters that stay connected whatever their app is told.
    stubborn_adapters: Vec<String>,
    /// Netskope Client: on, off, or not installed.
    netskope: Mutex<Option<bool>>,
    /// What stops Netskope Client turning off: "locked" or "password".
    netskope_lock: Option<&'static str>,
    notes: Mutex<Vec<String>>,
    files: Vec<PathBuf>,
    hibernate: bool,
    closed: Mutex<Vec<isize>>,
    ended: Mutex<Vec<u32>>,
    log: Mutex<Vec<String>>,
}

impl FakePc {
    fn note(&self, what: String) {
        self.log.lock().unwrap().push(what);
    }

    fn log(&self) -> Vec<String> {
        self.log.lock().unwrap().clone()
    }
}

impl Pc for FakePc {
    fn open_apps(&self) -> Vec<OpenApp> {
        let closed = self.closed.lock().unwrap();
        self.apps
            .iter()
            .filter(|app| app.windows.iter().any(|window| !closed.contains(window)))
            .cloned()
            .collect()
    }
    fn ask_to_close(&self, windows: &[isize]) {
        for &window in windows {
            self.note(format!("ask window {window}"));
            if !self.stubborn_windows.contains(&window) {
                self.closed.lock().unwrap().push(window);
            }
        }
    }
    fn still_open(&self, windows: &[isize]) -> Vec<isize> {
        let closed = self.closed.lock().unwrap();
        windows
            .iter()
            .copied()
            .filter(|window| !closed.contains(window))
            .collect()
    }
    fn programs(&self) -> Vec<Program> {
        let ended = self.ended.lock().unwrap();
        self.programs
            .iter()
            .filter(|program| !ended.contains(&program.pid))
            .cloned()
            .collect()
    }
    fn ask_program_to_close(&self, pid: u32) {
        self.note(format!("ask program {pid}"));
        if !self.stubborn_programs.contains(&pid) {
            self.ended.lock().unwrap().push(pid);
        }
    }
    fn is_running(&self, pid: u32) -> bool {
        self.programs.iter().any(|program| program.pid == pid) && !self.ended.lock().unwrap().contains(&pid)
    }
    fn force_close(&self, pid: u32) -> std::io::Result<()> {
        self.note(format!("end {pid}"));
        self.ended.lock().unwrap().push(pid);
        let mut closed = self.closed.lock().unwrap();
        for app in self.apps.iter().filter(|app| app.pids.contains(&pid)) {
            closed.extend(&app.windows);
        }
        Ok(())
    }
    fn program_name(&self, path: &Path) -> Option<String> {
        path.to_string_lossy().ends_with("slack.exe").then(|| "Slack".into())
    }
    fn vpn_connections(&self) -> Vec<String> {
        self.vpns.clone()
    }
    fn disconnect_vpn(&self, name: &str) -> bool {
        self.note(format!("hang up {name}"));
        true
    }
    fn network_adapters(&self) -> Vec<NetworkAdapter> {
        self.adapters.lock().unwrap().clone()
    }
    fn run(&self, program: &Path, args: &[&str], _limit: Duration) -> std::io::Result<bool> {
        let path = program.to_string_lossy();
        let file = path.rsplit(['\\', '/']).next().unwrap_or_default();
        self.note(format!("run {file} {}", args.last().unwrap_or(&"")));
        // A VPN app's command takes its adapter down.
        let word = match file {
            "tailscale.exe" => "tailscale",
            "vpncli.exe" => "cisco",
            "warp-cli.exe" => "cloudflare",
            "openvpn-gui.exe" => "tap-windows",
            _ => return Ok(true),
        };
        for adapter in self.adapters.lock().unwrap().iter_mut() {
            if adapter.description.to_lowercase().contains(word) && !self.stubborn_adapters.contains(&adapter.name) {
                adapter.connected = false;
            }
        }
        Ok(true)
    }
    fn run_for_output(&self, program: &Path, args: &[&str], _limit: Duration) -> std::io::Result<Option<String>> {
        assert!(program.ends_with(r"Netskope\STAgent\nsdiag.exe") || program.ends_with("nsdiag.exe"));
        self.note(format!("nsdiag {}", args.join(" ")));
        let mut on = self.netskope.lock().unwrap();
        let said = match (args, self.netskope_lock) {
            (["-f"], _) => match *on {
                Some(true) => "Client status:: enable.\r\nTunnel status:: NSTUNNEL_CONNECTED.\r\n",
                Some(false) => "Client status:: disable.\r\nTunnel status:: NSTUNNEL_DISCONNECTED.\r\n",
                None => "",
            },
            // Waiting for a password nobody types.
            (["-t", "disable"], Some("password")) => return Ok(None),
            (["-t", "disable"], Some(_)) => "Client disable is not allowed.",
            (["-t", "disable"], None) => {
                *on = Some(false);
                "Enable/disable client successful"
            }
            (["-t", "enable"], _) => {
                *on = Some(true);
                "Enable/disable client successful"
            }
            _ => "",
        };
        Ok(Some(said.into()))
    }
    fn remember(&self, note: &str, keep: bool) {
        let mut notes = self.notes.lock().unwrap();
        notes.retain(|kept| kept != note);
        if keep {
            notes.push(note.into());
        }
    }
    fn remembers(&self, note: &str) -> bool {
        self.notes.lock().unwrap().iter().any(|kept| kept == note)
    }
    fn exists(&self, path: &Path) -> bool {
        self.files.iter().any(|file| file == path)
    }
    fn power_off(&self, how: Off) -> std::io::Result<()> {
        self.note(format!("power off {how:?}"));
        Ok(())
    }
    fn suspend(&self, hibernate: bool) -> std::io::Result<()> {
        self.note(format!("suspend hibernate={hibernate}"));
        Ok(())
    }
    fn can_hibernate(&self) -> bool {
        self.hibernate
    }
    fn lock(&self) -> std::io::Result<()> {
        self.note("lock".into());
        Ok(())
    }
    fn tick(&self) -> Duration {
        Duration::ZERO
    }
}

fn app(name: &str, exe: &str, window: isize, pid: u32) -> OpenApp {
    OpenApp {
        name: name.into(),
        exe: exe.into(),
        path: Some(PathBuf::from(format!(r"C:\Apps\{exe}"))),
        windows: vec![window],
        pids: vec![pid],
        elsewhere: false,
    }
}

fn program(exe: &str, pid: u32) -> Program {
    Program {
        pid,
        exe: exe.into(),
        path: Some(PathBuf::from(format!(r"C:\Apps\{exe}"))),
        memory: 0,
    }
}

/// Answers the stuck-apps question with each answer in turn, then Leave.
struct Answers(Mutex<Vec<Stuck>>, Mutex<Vec<String>>);

impl Answers {
    fn new(answers: &[Stuck]) -> Self {
        Answers(
            Mutex::new(answers.iter().rev().copied().collect()),
            Mutex::new(Vec::new()),
        )
    }
}

impl Prompt for Answers {
    fn progress(&self, what: &str) {
        self.1.lock().unwrap().push(what.into());
    }
    fn stuck(&self, apps: &[String]) -> Stuck {
        self.1.lock().unwrap().push(format!("stuck: {}", apps.join(", ")));
        self.0.lock().unwrap().pop().unwrap_or(Stuck::Leave)
    }
}

fn step(json: &str) -> Step {
    serde_json::from_str(json).unwrap()
}

fn check(json: &str) -> Result<(), String> {
    Power::new().check_step(&step(json))
}

/// Plans and acts one step on the pretend PC, returning the plan and each item's outcome.
fn run(
    pc: &Arc<FakePc>,
    json: &str,
    lists: &AppLists,
    prompt: &dyn Prompt,
    stop: &StopFlag,
) -> (StepPlan, Vec<(String, ItemOutcome)>) {
    let power = Power::with_pc(pc.clone());
    let never_touch = NeverTouch::empty();
    let cx = WorkContext {
        stop,
        conditions: &[],
        never_touch: &never_touch,
        now: jiff::Timestamp::UNIX_EPOCH,
        apps: lists,
        own_files: handyman_module::OwnFiles::default(),
        prompt,
    };
    let step = step(json);
    let plan = power.plan(&step, &cx).unwrap();
    let mut outcomes = Vec::new();
    power
        .act(&step, &plan.items, &cx, &mut |index, outcome| {
            outcomes.push((plan.items[index].detail.clone().unwrap_or_default(), outcome));
        })
        .unwrap();
    (plan, outcomes)
}

fn groups(plan: &StepPlan) -> Vec<(&str, &str)> {
    plan.items
        .iter()
        .map(|item| (item.group.as_str(), item.detail.as_deref().unwrap_or("")))
        .collect()
}

fn lists(never: &[&str], also: &[&str]) -> AppLists {
    AppLists {
        never_close: never.iter().map(|name| name.to_string()).collect(),
        also_close: also.iter().map(|name| name.to_string()).collect(),
    }
}

fn busy_pc() -> FakePc {
    FakePc {
        apps: vec![
            app("Google Chrome", "chrome.exe", 1, 10),
            app("Spotify", "spotify.exe", 2, 20),
            app("Windows Security", "msmpeng.exe", 3, 30),
        ],
        programs: vec![
            program("chrome.exe", 10),
            program("spotify.exe", 20),
            program("slack.exe", 40),
            program("vmmemwsl", 50),
            program("tailscale-ipn.exe", 60),
            program("docker desktop.exe", 70),
        ],
        vpns: vec!["Work VPN".into()],
        ..FakePc::default()
    }
}

#[test]
fn close_everything_plans_apps_then_background_then_tools_then_vpns() {
    // Program Files may be elsewhere on the machine running the tests.
    let tailscale = std::env::var_os("ProgramFiles")
        .map_or_else(|| PathBuf::from(r"C:\Program Files"), PathBuf::from)
        .join(r"Tailscale\tailscale.exe");
    let pc = Arc::new(FakePc {
        files: vec![tailscale],
        ..busy_pc()
    });
    let (plan, _) = run(
        &pc,
        r#"{"type":"closeEverything"}"#,
        &lists(&["Spotify"], &["slack"]),
        &Unseen,
        &StopFlag::new(),
    );
    assert_eq!(
        groups(&plan),
        [
            (APPS, "Google Chrome"),
            (BACKGROUND, "Slack"),
            (DEV_TOOLS, "WSL"),
            (DEV_TOOLS, "Docker Desktop"),
            (VPN, "Work VPN"),
            (VPN, "Tailscale"),
        ]
    );
    // Windows' own parts and security software are never listed; the user's list is said.
    assert_eq!(plan.skipped.len(), 1);
    assert!(plan.skipped[0].why.contains("never-close list"));
    // VPNs went last, after the apps and tools.
    let log = pc.log();
    let first_vpn = log.iter().position(|line| line.starts_with("hang up")).unwrap();
    assert!(log[..first_vpn].iter().any(|line| line == "run wsl.exe --shutdown"));
    assert_eq!(log.last().map(String::as_str), Some("run tailscale.exe down"));
}

#[test]
fn switches_leave_out_tools_and_vpns() {
    let pc = Arc::new(busy_pc());
    let (plan, _) = run(
        &pc,
        r#"{"type":"closeEverything","wsl":false,"docker":false,"vpns":false}"#,
        &AppLists::default(),
        &Unseen,
        &StopFlag::new(),
    );
    assert_eq!(groups(&plan), [(APPS, "Google Chrome"), (APPS, "Spotify")]);
    assert!(check(r#"{"type":"closeEverything","wifi":false}"#).is_err());
}

#[test]
fn apps_close_politely_and_vpns_disconnect_last() {
    let pc = Arc::new(busy_pc());
    let (_, outcomes) = run(
        &pc,
        r#"{"type":"closeEverything","wsl":false,"docker":false}"#,
        &AppLists::default(),
        &Unseen,
        &StopFlag::new(),
    );
    assert!(
        outcomes
            .iter()
            .all(|(_, outcome)| *outcome == ItemOutcome::Done { freed: 0 })
    );
    let log = pc.log();
    assert_eq!(&log[..2], ["ask window 1", "ask window 2"]);
    assert_eq!(log.last().map(String::as_str), Some("hang up Work VPN"));
    // Nothing was forced.
    assert!(!log.iter().any(|line| line.starts_with("end")));
}

#[test]
fn an_app_that_wont_close_is_left_open_when_nobody_answers() {
    let pc = Arc::new(FakePc {
        stubborn_windows: vec![2],
        ..busy_pc()
    });
    let (_, outcomes) = run(
        &pc,
        r#"{"type":"closeEverything","wsl":false,"docker":false}"#,
        &AppLists::default(),
        &Unseen,
        &StopFlag::new(),
    );
    let spotify = outcomes.iter().find(|(name, _)| name == "Spotify").unwrap();
    assert!(matches!(&spotify.1, ItemOutcome::Skipped(why) if why.contains("unsaved work")));
    assert!(!pc.log().iter().any(|line| line.starts_with("end")));
    // The run went on to the VPN.
    assert!(pc.log().contains(&"hang up Work VPN".to_string()));
}

#[test]
fn an_app_on_another_desktop_is_closed_and_said_to_be_there_if_it_wont() {
    let mut pc = busy_pc();
    for app in &mut pc.apps {
        app.elsewhere = true;
    }
    let pc = Arc::new(FakePc {
        stubborn_windows: vec![2],
        ..pc
    });
    let answers = Answers::new(&[]);
    let (_, outcomes) = run(
        &pc,
        r#"{"type":"closeEverything","wsl":false,"docker":false,"vpns":false}"#,
        &AppLists::default(),
        &answers,
        &StopFlag::new(),
    );
    // Its windows were asked to close like any other.
    assert!(pc.log().contains(&"ask window 2".to_string()));
    let said = answers.1.lock().unwrap().clone();
    assert_eq!(said, ["Closing apps…", "stuck: Spotify (on another desktop)"]);
    let spotify = outcomes.iter().find(|(name, _)| name == "Spotify").unwrap();
    assert!(matches!(&spotify.1, ItemOutcome::Skipped(why) if why.contains("on another desktop")));
    assert!(
        outcomes
            .iter()
            .filter(|(name, _)| name != "Spotify")
            .all(|(_, outcome)| *outcome == ItemOutcome::Done { freed: 0 })
    );
}

#[test]
fn force_close_ends_an_app_after_asking() {
    let pc = Arc::new(FakePc {
        stubborn_windows: vec![2],
        ..busy_pc()
    });
    let answers = Answers::new(&[Stuck::Wait, Stuck::ForceClose]);
    let (_, outcomes) = run(
        &pc,
        r#"{"type":"closeEverything","wsl":false,"docker":false,"vpns":false}"#,
        &AppLists::default(),
        &answers,
        &StopFlag::new(),
    );
    assert!(
        outcomes
            .iter()
            .all(|(_, outcome)| *outcome == ItemOutcome::Done { freed: 0 })
    );
    assert!(pc.log().contains(&"end 20".to_string()));
    let said = answers.1.lock().unwrap().clone();
    assert_eq!(said, ["Closing apps…", "stuck: Spotify", "stuck: Spotify"]);
}

#[test]
fn cancel_stops_the_run_before_vpns() {
    let pc = Arc::new(FakePc {
        stubborn_windows: vec![2],
        ..busy_pc()
    });
    let stop = StopFlag::new();
    let (_, outcomes) = run(
        &pc,
        r#"{"type":"closeEverything","wsl":false,"docker":false}"#,
        &AppLists::default(),
        &Answers::new(&[Stuck::Cancel]),
        &stop,
    );
    assert!(stop.is_stopped());
    assert!(!pc.log().iter().any(|line| line.starts_with("hang up")));
    let spotify = outcomes.iter().find(|(name, _)| name == "Spotify").unwrap();
    assert!(matches!(&spotify.1, ItemOutcome::Skipped(_)));
}

#[test]
fn file_explorer_is_never_forced() {
    let pc = Arc::new(FakePc {
        apps: vec![app("Documents", "explorer.exe", 9, 90)],
        programs: vec![program("explorer.exe", 90)],
        stubborn_windows: vec![9],
        ..FakePc::default()
    });
    let (_, outcomes) = run(
        &pc,
        r#"{"type":"closeEverything"}"#,
        &AppLists::default(),
        &Answers::new(&[Stuck::ForceClose]),
        &StopFlag::new(),
    );
    assert!(matches!(&outcomes[0].1, ItemOutcome::Skipped(why) if why.contains("File Explorer")));
    assert!(!pc.log().contains(&"end 90".to_string()));
}

#[test]
fn background_programs_that_ignore_a_close_are_ended() {
    let pc = Arc::new(FakePc {
        programs: vec![program("steam.exe", 77)],
        stubborn_programs: vec![77],
        ..FakePc::default()
    });
    let (plan, outcomes) = run(
        &pc,
        r#"{"type":"closeEverything"}"#,
        &lists(&[], &["Steam"]),
        &Unseen,
        &StopFlag::new(),
    );
    assert_eq!(groups(&plan), [(BACKGROUND, "steam")]);
    assert_eq!(outcomes[0].1, ItemOutcome::Done { freed: 0 });
    assert_eq!(pc.log(), ["ask program 77", "end 77"]);
}

#[test]
fn close_apps_finds_apps_by_either_name() {
    let pc = Arc::new(busy_pc());
    let (plan, outcomes) = run(
        &pc,
        r#"{"type":"closeApps","apps":["chrome","slack.exe","Notion","Spotify"]}"#,
        &lists(&["spotify.exe"], &[]),
        &Unseen,
        &StopFlag::new(),
    );
    assert_eq!(groups(&plan), [(APPS, "Google Chrome"), (BACKGROUND, "slack.exe")]);
    let why: Vec<&str> = plan.skipped.iter().map(|skipped| skipped.why.as_str()).collect();
    assert_eq!(why, ["Notion isn't running.", "Spotify is on your never-close list."]);
    assert_eq!(outcomes.len(), 2);
    assert!(check(r#"{"type":"closeApps","apps":[" "]}"#).is_err());
    assert!(check(r#"{"type":"closeApps","apps":["slack.exe"]}"#).is_ok());
}

#[test]
fn a_program_windows_wont_name_is_still_found() {
    let mut elevated = program("tool.exe", 5);
    elevated.path = None;
    let pc = Arc::new(FakePc {
        programs: vec![elevated],
        ..FakePc::default()
    });
    let (_, outcomes) = run(
        &pc,
        r#"{"type":"closeApps","apps":["tool"]}"#,
        &AppLists::default(),
        &Unseen,
        &StopFlag::new(),
    );
    assert_eq!(outcomes[0].1, ItemOutcome::Done { freed: 0 });
    assert_eq!(pc.log(), ["ask program 5"]);
}

#[test]
fn power_steps_do_one_thing_each() {
    for (json, said) in [
        (r#"{"type":"shutDown"}"#, "power off ShutDown"),
        (r#"{"type":"restart"}"#, "power off Restart"),
        (r#"{"type":"signOut"}"#, "power off SignOut"),
        (r#"{"type":"sleep"}"#, "suspend hibernate=false"),
        (r#"{"type":"lock"}"#, "lock"),
    ] {
        let pc = Arc::new(FakePc::default());
        let (plan, outcomes) = run(&pc, json, &AppLists::default(), &Unseen, &StopFlag::new());
        assert_eq!(plan.items.len(), 1);
        assert_eq!(plan.items[0].change, Change::Power);
        assert_eq!(outcomes[0].1, ItemOutcome::Done { freed: 0 });
        assert_eq!(pc.log(), [said]);
    }
}

#[test]
fn a_stopped_run_doesnt_shut_down() {
    let pc = Arc::new(FakePc::default());
    let stop = StopFlag::new();
    stop.stop();
    let (_, outcomes) = run(&pc, r#"{"type":"shutDown"}"#, &AppLists::default(), &Unseen, &stop);
    assert!(outcomes.is_empty());
    assert!(pc.log().is_empty());
}

/// Cancels at the last moment.
struct ChangedMyMind;

impl Prompt for ChangedMyMind {
    fn last_chance(&self, _what: &str) -> bool {
        false
    }
}

#[test]
fn cancelling_at_the_last_moment_keeps_the_pc_on() {
    let pc = Arc::new(FakePc::default());
    let stop = StopFlag::new();
    let (_, outcomes) = run(
        &pc,
        r#"{"type":"restart"}"#,
        &AppLists::default(),
        &ChangedMyMind,
        &stop,
    );
    assert!(pc.log().is_empty());
    assert!(stop.is_stopped());
    assert!(matches!(&outcomes[0].1, ItemOutcome::Skipped(_)));
    // Sleep has no last chance: it ends nothing.
    let (_, outcomes) = run(
        &pc,
        r#"{"type":"sleep"}"#,
        &AppLists::default(),
        &ChangedMyMind,
        &StopFlag::new(),
    );
    assert_eq!(outcomes[0].1, ItemOutcome::Done { freed: 0 });
}

#[test]
fn hibernate_needs_hibernation_turned_on() {
    let off = Power::with_pc(Arc::new(FakePc::default()));
    let never_touch = NeverTouch::empty();
    let cx = WorkContext {
        stop: &StopFlag::new(),
        conditions: &[],
        never_touch: &never_touch,
        now: jiff::Timestamp::UNIX_EPOCH,
        apps: &AppLists::default(),
        own_files: handyman_module::OwnFiles::default(),
        prompt: &Unseen,
    };
    let hibernate = step(r#"{"type":"hibernate"}"#);
    assert!(
        off.plan(&hibernate, &cx)
            .unwrap_err()
            .contains("Hibernate is turned off")
    );
    let on = Power::with_pc(Arc::new(FakePc {
        hibernate: true,
        ..FakePc::default()
    }));
    assert_eq!(on.plan(&hibernate, &cx).unwrap().items.len(), 1);
}

#[test]
fn shutting_down_closes_everything_then_cleans_up_first() {
    let power = Power::new();
    let kinds = |json: &str| -> Vec<(String, bool)> {
        power
            .lead_ins(&step(json))
            .into_iter()
            .map(|lead| (lead.step.kind, lead.must_finish))
            .collect()
    };
    let both = vec![("closeEverything".to_string(), true), ("clearTemp".to_string(), false)];
    assert_eq!(kinds(r#"{"type":"shutDown"}"#), both);
    assert_eq!(kinds(r#"{"type":"restart"}"#), both);
    assert_eq!(
        kinds(r#"{"type":"signOut","cleanUpFirst":false}"#),
        [("closeEverything".to_string(), true)]
    );
    assert!(kinds(r#"{"type":"shutDown","cleanUpFirst":false,"closeEverythingFirst":false}"#).is_empty());
    assert!(kinds(r#"{"type":"sleep"}"#).is_empty());
}

#[test]
fn shut_down_ticks_default_to_on() {
    let ticks: PowerOff = settings(&step(r#"{"type":"shutDown"}"#)).unwrap();
    assert!(ticks.clean_up_first && ticks.close_everything_first);
    assert!(check(r#"{"type":"shutDown","cleanUp":true}"#).is_err());
}

#[test]
fn ready_made_tasks_have_their_shortcuts() {
    let made = Power::new().ready_made();
    let keys: Vec<String> = made
        .iter()
        .filter_map(|recipe| recipe.when.first())
        .map(|trigger| serde_json::to_string(trigger).unwrap())
        .collect();
    assert!(keys.iter().all(|keys| keys.contains("Win+Ctrl+Alt+")));
    assert!(made.iter().all(|recipe| recipe.shortcut().is_some()));
    assert_eq!(keys.len(), 3);
    // A shortcut only asks, so they start on.
    assert!(made.iter().all(|recipe| recipe.enabled));
    for recipe in &made {
        for step in &recipe.steps {
            assert_eq!(Power::new().check_step(step), Ok(()));
        }
    }
}

#[test]
fn names_match_programs_and_apps() {
    assert!(names("Slack", "slack.exe", ""));
    assert!(names("slack.exe", "slack.exe", ""));
    assert!(names("SLACK", "slack.exe", ""));
    assert!(names("google chrome", "chrome.exe", "Google Chrome"));
    assert!(!names("", "slack.exe", ""));
    assert!(!names("slac", "slack.exe", ""));
}

/// Program Files may be elsewhere on the machine running the tests.
fn program_files(x86: bool, rest: &str) -> PathBuf {
    let (name, usual) = if x86 {
        ("ProgramFiles(x86)", r"C:\Program Files (x86)")
    } else {
        ("ProgramFiles", r"C:\Program Files")
    };
    std::env::var_os(name)
        .map_or_else(|| PathBuf::from(usual), PathBuf::from)
        .join(rest)
}

fn adapter(name: &str, description: &str, kind: u32, connected: bool) -> NetworkAdapter {
    NetworkAdapter {
        name: name.into(),
        description: description.into(),
        kind,
        connected,
    }
}

fn vpn_outcomes(pc: &Arc<FakePc>, lists: &AppLists) -> (StepPlan, Vec<(String, ItemOutcome)>) {
    run(
        pc,
        r#"{"type":"closeEverything","wsl":false,"docker":false,"gradle":false}"#,
        lists,
        &Unseen,
        &StopFlag::new(),
    )
}

const CISCO_ADAPTER: &str = "Cisco Secure Client Virtual Miniport Adapter for Windows x64";

#[test]
fn a_vpn_app_is_found_by_its_adapter_and_checked_after() {
    // Cisco's window isn't open, but its connection is up.
    let pc = Arc::new(FakePc {
        adapters: Mutex::new(vec![adapter("Ethernet 4", CISCO_ADAPTER, 6, true)]),
        files: vec![program_files(true, r"Cisco\Cisco Secure Client\vpncli.exe")],
        ..FakePc::default()
    });
    let (plan, outcomes) = vpn_outcomes(&pc, &AppLists::default());
    assert_eq!(groups(&plan), [(VPN, "Cisco Secure Client")]);
    assert_eq!(outcomes[0].1, ItemOutcome::Done { freed: 0 });
    assert!(pc.log().contains(&"run vpncli.exe disconnect".to_string()));
}

#[test]
fn a_vpn_that_stays_connected_is_said() {
    let pc = Arc::new(FakePc {
        adapters: Mutex::new(vec![adapter("Ethernet 4", CISCO_ADAPTER, 6, true)]),
        stubborn_adapters: vec!["Ethernet 4".into()],
        files: vec![program_files(true, r"Cisco\Cisco Secure Client\vpncli.exe")],
        ..FakePc::default()
    });
    let (_, outcomes) = vpn_outcomes(&pc, &AppLists::default());
    let ItemOutcome::Skipped(why) = &outcomes[0].1 else {
        panic!("{outcomes:?}")
    };
    assert!(why.contains("still connected"), "{why}");
}

#[test]
fn vpns_handyman_cant_turn_off_are_named_and_other_adapters_left_out() {
    let pc = Arc::new(FakePc {
        vpns: vec!["Work VPN".into()],
        adapters: Mutex::new(vec![
            // Windows' own VPN, already in the plan by name.
            adapter("Work VPN", "Work VPN", 23, true),
            adapter("Ethernet 2", "PANGP Virtual Ethernet Adapter Secure", 6, true),
            adapter("Ethernet 5", "Wintun Userspace Tunnel", 53, true),
            adapter("Ethernet 6", "Fortinet SSL VPN Virtual Ethernet Adapter", 6, false),
            adapter("vEthernet (WSL)", "Hyper-V Virtual Ethernet Adapter", 6, true),
            adapter(
                "Teredo Tunneling Pseudo-Interface",
                "Microsoft Teredo Tunneling Adapter",
                131,
                true,
            ),
            adapter("Wi-Fi", "Intel(R) Wi-Fi 6E AX211 160MHz", 71, true),
        ]),
        ..FakePc::default()
    });
    let (plan, outcomes) = vpn_outcomes(&pc, &AppLists::default());
    assert_eq!(groups(&plan), [(VPN, "Work VPN")]);
    assert_eq!(outcomes.len(), 1);
    let why: Vec<&str> = plan.skipped.iter().map(|skipped| skipped.why.as_str()).collect();
    assert_eq!(why.len(), 2, "{why:?}");
    assert!(why[0].starts_with("GlobalProtect is connected. Handyman can't turn it off"));
    assert!(why[1].contains("Ethernet 5 (Wintun Userspace Tunnel)"));
}

#[test]
fn a_vpn_on_the_never_close_list_stays_on() {
    let pc = Arc::new(FakePc {
        programs: vec![program("tailscale-ipn.exe", 60)],
        adapters: Mutex::new(vec![adapter("Tailscale", "Tailscale Tunnel", 53, true)]),
        files: vec![program_files(false, r"Tailscale\tailscale.exe")],
        ..FakePc::default()
    });
    let (plan, _) = vpn_outcomes(&pc, &lists(&["Tailscale"], &[]));
    assert!(plan.items.is_empty());
    assert!(plan.skipped[0].why.contains("never-close list"));
}

fn netskope_pc(on: bool, lock: Option<&'static str>) -> Arc<FakePc> {
    Arc::new(FakePc {
        programs: vec![program("stagentsvc.exe", 80), program("stagentui.exe", 81)],
        netskope: Mutex::new(Some(on)),
        netskope_lock: lock,
        files: vec![program_files(false, r"Netskope\STAgent\nsdiag.exe")],
        ..FakePc::default()
    })
}

#[test]
fn netskope_is_turned_off_and_back_on_after_the_restart() {
    let pc = netskope_pc(true, None);
    let (plan, outcomes) = vpn_outcomes(&pc, &AppLists::default());
    assert_eq!(groups(&plan), [(VPN, NETSKOPE)]);
    assert_eq!(outcomes[0].1, ItemOutcome::Done { freed: 0 });
    assert_eq!(*pc.netskope.lock().unwrap(), Some(false));
    assert!(pc.remembers(NETSKOPE_OFF));

    // At the next sign-in, Handyman turns it back on, once.
    assert_eq!(crate::vpn::after_sign_in(pc.as_ref()), None);
    assert_eq!(*pc.netskope.lock().unwrap(), Some(true));
    assert!(!pc.remembers(NETSKOPE_OFF));
    let before = pc.log().len();
    assert_eq!(crate::vpn::after_sign_in(pc.as_ref()), None);
    assert_eq!(pc.log().len(), before);
}

#[test]
fn netskope_turned_off_by_you_stays_off() {
    let pc = netskope_pc(false, None);
    let (plan, _) = vpn_outcomes(&pc, &AppLists::default());
    assert!(plan.items.is_empty() && plan.skipped.is_empty());
    // Handyman didn't turn it off, so it doesn't turn it back on.
    assert_eq!(crate::vpn::after_sign_in(pc.as_ref()), None);
    assert_eq!(*pc.netskope.lock().unwrap(), Some(false));
}

#[test]
fn netskope_that_your_organisation_keeps_on_is_said() {
    for (lock, words) in [
        ("locked", "your organisation may not allow it"),
        ("password", "wants a password"),
    ] {
        let pc = netskope_pc(true, Some(lock));
        let (_, outcomes) = vpn_outcomes(&pc, &AppLists::default());
        let ItemOutcome::Skipped(why) = &outcomes[0].1 else {
            panic!("{outcomes:?}")
        };
        assert!(why.contains(words), "{why}");
        assert_eq!(*pc.netskope.lock().unwrap(), Some(true));
        assert!(!pc.remembers(NETSKOPE_OFF));
    }
}

#[test]
fn nsdiag_says_whether_netskope_is_on() {
    assert_eq!(
        client_status("Gateway:: gw.example\r\nClient status:: enable.\r\n"),
        Some(true)
    );
    assert_eq!(client_status("client status ::disable."), Some(false));
    assert_eq!(client_status("Tunnel status:: NSTUNNEL_CONNECTED."), None);
    assert_eq!(client_status(""), None);
}
