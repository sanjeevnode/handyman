//! VPNs, which Close everything turns off last. Windows' own VPN connections are hung up
//! directly. VPN apps are found by their network adapter, or by their own program running,
//! and turned off with their own command where there is one; Handyman then checks that the
//! connection really went. A VPN it can't turn off is named in the result, never passed over.
//!
//! Netskope Client is turned off with its nsdiag tool, which says whether the client is on.
//! It stays off through a restart, so when Close everything turned it off, Handyman turns it
//! back on at the next sign-in.

use std::path::{Path, PathBuf};
use std::time::Duration;

use handyman_module::{AppLists, ItemOutcome, PlanItem, SkippedItem};

use crate::close::{VPN, item, listed};
use crate::pc::{NetworkAdapter, Pc, Program, env_folder};

pub const TAILSCALE: &str = "Tailscale";
pub const OPENVPN: &str = "OpenVPN";
pub const CISCO: &str = "Cisco Secure Client";
pub const WARP: &str = "Cloudflare WARP";
pub const NETSKOPE: &str = "Netskope Client";

/// The note kept while Netskope Client is off because Close everything turned it off.
pub const NETSKOPE_OFF: &str = "netskope-turned-off";

/// How long a VPN app's own command gets.
const COMMAND_WAIT: Duration = Duration::from_secs(30);
/// How long nsdiag gets to say whether Netskope Client is on.
const STATUS_WAIT: Duration = Duration::from_secs(10);
/// How many ticks a connection gets to go after its app says it disconnected: 15 seconds.
const GONE_TICKS: u32 = 60;
/// How many times nsdiag is asked again, four ticks apart, after turning Netskope off or on.
const STATUS_TRIES: u32 = 5;
/// At sign-in, how many times Handyman asks whether Netskope Client is on, 40 ticks (ten
/// seconds) apart, while its service starts.
const SIGN_IN_TRIES: u32 = 12;

/// How Handyman turns a VPN app off.
enum Off {
    /// Its own command: where the program is, when it can be run now, and what to tell it.
    Command(fn(&dyn Pc, &[Program]) -> Option<PathBuf>, &'static [&'static str]),
    /// Netskope Client's nsdiag.
    Netskope,
    /// Handyman knows no way, so the result says to turn it off in the app.
    Unknown,
}

struct Client {
    name: &'static str,
    /// Words in its network adapter's name or description, lowercase.
    adapter: &'static [&'static str],
    /// Its own programs, lowercase. One of them running is enough to try the app's command,
    /// for a VPN whose adapter Windows doesn't show as connected.
    programs: &'static [&'static str],
    off: Off,
}

const fn client(name: &'static str, adapter: &'static [&'static str]) -> Client {
    Client {
        name,
        adapter,
        programs: &[],
        off: Off::Unknown,
    }
}

/// VPN apps by their adapters. Apps with a common kind of adapter, OpenVPN's TAP and
/// WireGuard, come last, so an app using one under its own name is known by that name.
const CLIENTS: &[Client] = &[
    Client {
        name: TAILSCALE,
        adapter: &["tailscale"],
        programs: &["tailscale-ipn.exe"],
        off: Off::Command(tailscale, &["down"]),
    },
    Client {
        name: CISCO,
        adapter: &["cisco anyconnect", "cisco secure client", "cisco systems vpn"],
        programs: &["vpnui.exe", "csc_ui.exe"],
        off: Off::Command(cisco_cli, &["disconnect"]),
    },
    Client {
        name: WARP,
        adapter: &["cloudflare warp", "cloudflarewarp"],
        programs: &[],
        off: Off::Command(warp_cli, &["--accept-tos", "disconnect"]),
    },
    Client {
        name: NETSKOPE,
        adapter: &["netskope"],
        programs: &["stagentui.exe", "stagentsvc.exe"],
        off: Off::Netskope,
    },
    client("GlobalProtect", &["pangp", "globalprotect"]),
    client("FortiClient", &["fortinet", "forticlient"]),
    client("Ivanti Secure Access", &["ivanti", "pulse secure", "juniper networks"]),
    client("Zscaler", &["zscaler"]),
    client("Check Point VPN", &["check point"]),
    client("SonicWall", &["sonicwall"]),
    client("Mullvad VPN", &["mullvad"]),
    client("NordVPN", &["nordlynx", "nordvpn"]),
    client("Proton VPN", &["protonvpn", "proton vpn"]),
    client("ExpressVPN", &["expressvpn"]),
    client("Surfshark", &["surfshark"]),
    client("Private Internet Access", &["private internet access"]),
    client("Hamachi", &["hamachi"]),
    client("ZeroTier", &["zerotier"]),
    Client {
        name: OPENVPN,
        adapter: &["openvpn", "tap-windows adapter"],
        programs: &["openvpn-gui.exe"],
        off: Off::Command(openvpn_gui, &["--command", "disconnect_all"]),
    },
    client("WireGuard", &["wireguard"]),
];

/// Adapters that are virtual but not a VPN: virtual machines, containers and Windows' own
/// IPv6 tunnels.
const NOT_VPN: &[&str] = &[
    "hyper-v",
    "vethernet",
    "vmware",
    "virtualbox",
    "docker",
    "wsl",
    "loopback",
    "teredo",
    "isatap",
    "6to4",
    "ip-https",
    "parallels",
    "kernel debug",
    "wi-fi direct",
    "bluetooth",
];

/// Interface types a VPN with no adapter Handyman knows uses: a dial-up or VPN link (PPP),
/// a virtual adapter and a tunnel.
const VPN_KINDS: &[u32] = &[23, 53, 131];

/// What an adapter is, as far as VPNs go.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    App(&'static str),
    Unknown,
}

fn kind(adapter: &NetworkAdapter) -> Option<Kind> {
    let text = format!("{} {}", adapter.name, adapter.description).to_lowercase();
    if let Some(client) = CLIENTS
        .iter()
        .find(|client| client.adapter.iter().any(|word| text.contains(word)))
    {
        return Some(Kind::App(client.name));
    }
    if NOT_VPN.iter().any(|word| text.contains(word)) {
        return None;
    }
    VPN_KINDS.contains(&adapter.kind).then_some(Kind::Unknown)
}

/// Whether one of the app's adapters carries traffic now.
fn app_connected(pc: &dyn Pc, name: &str) -> bool {
    pc.network_adapters()
        .iter()
        .any(|adapter| adapter.connected && matches!(kind(adapter), Some(Kind::App(app)) if app == name))
}

fn left_on(name: &str) -> SkippedItem {
    SkippedItem {
        path: None,
        why: format!(
            "{name} is connected. Handyman can't turn it off, so it was left on: disconnect it from its icon in the tray or its own window."
        ),
    }
}

/// Adds the VPNs to turn off to the plan, and the ones Handyman can't turn off to what it
/// leaves, with why.
pub fn plan(
    pc: &dyn Pc,
    programs: &[Program],
    lists: &AppLists,
    items: &mut Vec<PlanItem>,
    skipped: &mut Vec<SkippedItem>,
) {
    let windows_own = pc.vpn_connections();
    for name in &windows_own {
        if listed(&lists.never_close, "", name) {
            skipped.push(SkippedItem {
                path: None,
                why: format!("{name} is on your never-close list, so it was left connected."),
            });
        } else {
            items.push(item(VPN, None, name));
        }
    }

    // A connected Windows VPN shows as an adapter too, named after the connection.
    let mut apps_on: Vec<&'static str> = Vec::new();
    let mut unknown: Vec<NetworkAdapter> = Vec::new();
    for adapter in pc.network_adapters() {
        if !adapter.connected
            || windows_own
                .iter()
                .any(|name| *name == adapter.name || *name == adapter.description)
        {
            continue;
        }
        match kind(&adapter) {
            Some(Kind::App(name)) if !apps_on.contains(&name) => apps_on.push(name),
            Some(Kind::Unknown) => unknown.push(adapter),
            _ => {}
        }
    }

    let running = |exe: &&str| programs.iter().any(|program| program.exe == *exe);
    for client in CLIENTS {
        let connected = apps_on.contains(&client.name);
        if !connected && !client.programs.iter().any(running) {
            continue;
        }
        let never = listed(&lists.never_close, "", client.name)
            || client.programs.iter().any(|exe| listed(&lists.never_close, exe, ""));
        if never {
            if connected {
                skipped.push(SkippedItem {
                    path: None,
                    why: format!("{} is on your never-close list, so it was left on.", client.name),
                });
            }
            continue;
        }
        match &client.off {
            Off::Command(find, _) => match find(pc, programs) {
                Some(program) => items.push(item(VPN, Some(program), client.name)),
                None if connected => skipped.push(left_on(client.name)),
                None => {}
            },
            Off::Netskope => match nsdiag(pc) {
                // Off already: nothing to do.
                Some(tool) if netskope_on(pc, &tool) == Some(false) => {}
                Some(tool) => items.push(item(VPN, Some(tool), NETSKOPE)),
                None => skipped.push(SkippedItem {
                    path: None,
                    why: "Netskope Client is running, but its nsdiag tool isn't in its usual folder, so Handyman can't turn it off. Turn it off from its icon in the tray.".into(),
                }),
            },
            Off::Unknown if connected => skipped.push(left_on(client.name)),
            Off::Unknown => {}
        }
    }

    for adapter in unknown {
        skipped.push(SkippedItem {
            path: None,
            why: format!(
                "The VPN connection {} ({}) is on, and Handyman doesn't know which app it belongs to, so it was left on. Turn it off in that app.",
                adapter.name, adapter.description
            ),
        });
    }
}

/// Turns one VPN off: Windows' own connections directly, VPN apps with their own command,
/// then checks that they went.
pub fn disconnect(pc: &dyn Pc, item: &PlanItem) -> ItemOutcome {
    let name = item.detail.clone().unwrap_or_default();
    let Some(program) = item.path.as_deref() else {
        return if pc.disconnect_vpn(&name) {
            ItemOutcome::Done { freed: 0 }
        } else {
            ItemOutcome::Skipped("It was already disconnected.".into())
        };
    };
    if name == NETSKOPE {
        return netskope_off(pc, program);
    }
    let Some(Off::Command(_, args)) = CLIENTS
        .iter()
        .find(|client| client.name == name)
        .map(|client| &client.off)
    else {
        return ItemOutcome::Skipped("Handyman doesn't know how to disconnect it.".into());
    };
    let was_connected = app_connected(pc, &name);
    let said_done = match pc.run(program, args, COMMAND_WAIT) {
        Ok(said_done) => said_done,
        Err(error) => return ItemOutcome::Failed(format!("{} couldn't be started: {error}", program.display())),
    };
    if !was_connected {
        // Its adapter wasn't seen, so its own answer is all there is to go on.
        return if said_done {
            ItemOutcome::Done { freed: 0 }
        } else {
            ItemOutcome::Skipped(format!(
                "{name} didn't say it disconnected. Check it in its own window."
            ))
        };
    }
    for _ in 0..GONE_TICKS {
        if !app_connected(pc, &name) {
            return ItemOutcome::Done { freed: 0 };
        }
        std::thread::sleep(pc.tick());
    }
    ItemOutcome::Skipped(format!(
        "{name} is still connected. Your organisation may not allow turning it off here: disconnect it from its own window if you can."
    ))
}

fn netskope_off(pc: &dyn Pc, tool: &Path) -> ItemOutcome {
    if netskope_on(pc, tool) == Some(false) {
        return ItemOutcome::Skipped("It was already off.".into());
    }
    let said = match pc.run_for_output(tool, &["-t", "disable"], COMMAND_WAIT) {
        Ok(said) => said,
        Err(error) => return ItemOutcome::Failed(format!("{} couldn't be started: {error}", tool.display())),
    };
    match netskope_settles(pc, tool, false) {
        Some(false) => {
            pc.remember(NETSKOPE_OFF, true);
            ItemOutcome::Done { freed: 0 }
        }
        // Still on. No answer means nsdiag sat waiting for a password nobody typed.
        Some(true)
            if said
                .as_deref()
                .is_none_or(|said| said.to_lowercase().contains("password")) =>
        {
            ItemOutcome::Skipped(
                "Netskope Client wants a password from your IT team before it turns off, so it was left on.".into(),
            )
        }
        Some(true) => ItemOutcome::Skipped(
            "Netskope Client didn't turn off, so it was left on: your organisation may not allow it. If its tray icon offers to disable it, use that.".into(),
        ),
        None => {
            ItemOutcome::Skipped("Netskope Client didn't say whether it turned off. Check its icon in the tray.".into())
        }
    }
}

/// When Windows starts Handyman at sign-in: turns Netskope Client back on if Close
/// everything turned it off before. What to tell the user, when something went wrong.
pub fn after_sign_in(pc: &dyn Pc) -> Option<String> {
    if !pc.remembers(NETSKOPE_OFF) {
        return None;
    }
    let Some(tool) = nsdiag(pc) else {
        pc.remember(NETSKOPE_OFF, false);
        return None;
    };
    // Its service may still be starting, so give it a couple of minutes to answer.
    let mut on = None;
    for attempt in 0..SIGN_IN_TRIES {
        if attempt > 0 {
            std::thread::sleep(pc.tick() * 40);
        }
        on = netskope_on(pc, &tool);
        if on.is_some() {
            break;
        }
    }
    pc.remember(NETSKOPE_OFF, false);
    match on {
        // Your organisation's settings turned it back on already.
        Some(true) => None,
        Some(false) => {
            let _ = pc.run_for_output(&tool, &["-t", "enable"], COMMAND_WAIT);
            (netskope_settles(pc, &tool, true) != Some(true)).then(|| {
                "Handyman turned Netskope Client off when it closed everything, and couldn't turn it back on. Turn it on from its icon in the tray.".into()
            })
        }
        None => Some(
            "Handyman turned Netskope Client off when it closed everything, and couldn't check it after the restart. If it is still off, turn it on from its icon in the tray.".into(),
        ),
    }
}

/// Asks nsdiag a few times until Netskope Client is on or off, as wanted. What it said
/// last: `None` when it never said.
fn netskope_settles(pc: &dyn Pc, tool: &Path, wanted: bool) -> Option<bool> {
    let mut last = None;
    for attempt in 0..STATUS_TRIES {
        if attempt > 0 {
            std::thread::sleep(pc.tick() * 4);
        }
        last = netskope_on(pc, tool).or(last);
        if last == Some(wanted) {
            break;
        }
    }
    last
}

/// Whether Netskope Client is on, from `nsdiag -f`. `None` when it doesn't say.
fn netskope_on(pc: &dyn Pc, tool: &Path) -> Option<bool> {
    let said = pc.run_for_output(tool, &["-f"], STATUS_WAIT).ok().flatten()?;
    client_status(&said)
}

/// Reads "Client status:: enable." or "Client status:: disable." from what nsdiag printed.
pub fn client_status(said: &str) -> Option<bool> {
    said.lines().find_map(|line| {
        let (label, value) = line.split_once("::")?;
        if !label.trim().eq_ignore_ascii_case("client status") {
            return None;
        }
        let value = value.trim().to_lowercase();
        if value.starts_with("disable") {
            Some(false)
        } else if value.starts_with("enable") {
            Some(true)
        } else {
            None
        }
    })
}

/// Netskope's nsdiag: the 64-bit client's folder first, then the 32-bit one's.
fn nsdiag(pc: &dyn Pc) -> Option<PathBuf> {
    [
        env_folder("ProgramFiles", r"C:\Program Files"),
        env_folder("ProgramFiles(x86)", r"C:\Program Files (x86)"),
    ]
    .into_iter()
    .map(|folder| folder.join(r"Netskope\STAgent\nsdiag.exe"))
    .find(|path| pc.exists(path))
}

fn tailscale(pc: &dyn Pc, _: &[Program]) -> Option<PathBuf> {
    let cli = env_folder("ProgramFiles", r"C:\Program Files").join(r"Tailscale\tailscale.exe");
    pc.exists(&cli).then_some(cli)
}

/// OpenVPN GUI passes the command to the copy already running, so only while it runs.
fn openvpn_gui(pc: &dyn Pc, programs: &[Program]) -> Option<PathBuf> {
    let gui = env_folder("ProgramFiles", r"C:\Program Files").join(r"OpenVPN\bin\openvpn-gui.exe");
    (programs.iter().any(|program| program.exe == "openvpn-gui.exe") && pc.exists(&gui)).then_some(gui)
}

fn cisco_cli(pc: &dyn Pc, _: &[Program]) -> Option<PathBuf> {
    let x86 = env_folder("ProgramFiles(x86)", r"C:\Program Files (x86)");
    [
        x86.join(r"Cisco\Cisco Secure Client\vpncli.exe"),
        x86.join(r"Cisco\Cisco AnyConnect Secure Mobility Client\vpncli.exe"),
    ]
    .into_iter()
    .find(|path| pc.exists(path))
}

fn warp_cli(pc: &dyn Pc, _: &[Program]) -> Option<PathBuf> {
    let cli = env_folder("ProgramFiles", r"C:\Program Files").join(r"Cloudflare\Cloudflare WARP\warp-cli.exe");
    pc.exists(&cli).then_some(cli)
}
