//! What the SSH screen does: the GitHub key, servers from PEM files, trusting a server's
//! key, testing a connection, the SSH agent and Git. Works on the user's `.ssh` folder.

use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::config::{self, Entry};
use crate::output;
use crate::tools::{self, openssh};

/// How long a connection test may take.
const TEST_LIMIT: Duration = Duration::from_secs(25);
/// How long other tools may take.
const TOOL_LIMIT: Duration = Duration::from_secs(20);
/// How many copies of the config the backups folder keeps.
const BACKUPS: usize = 10;
/// The key file Handyman makes for GitHub.
const GITHUB_KEY: &str = "id_ed25519_github";
/// Where GitHub takes a new key.
pub const GITHUB_NEW_KEY_PAGE: &str = "https://github.com/settings/ssh/new";

/// Windows' SSH agent service.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Agent {
    Running,
    Stopped,
    /// Windows ships it turned off: it needs admin once to turn on.
    Disabled,
    /// Not on this PC, or not Windows.
    Missing,
}

/// The tools the screen checks first.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Tools {
    /// Windows' OpenSSH client: `ssh` and `ssh-keygen`.
    pub openssh: bool,
    pub agent: Agent,
    /// Git for Windows is installed.
    pub git: bool,
    /// Git uses Windows' SSH, so the agent works for it too.
    pub git_uses_windows_ssh: bool,
}

/// A key as the screen shows it. Never the private key.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Key {
    /// The private key's file, such as `C:\Users\sam\.ssh\id_ed25519_github`.
    pub path: String,
    /// The public key, one line, to paste into GitHub.
    pub public_key: String,
    /// "ED25519 SHA256:…"
    pub fingerprint: String,
    /// The picture ssh-keygen draws for the key.
    pub art: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Github {
    /// The key Handyman set up for GitHub.
    pub key: Option<Key>,
    /// The user has their own `Host github.com` entry, which Handyman leaves alone.
    pub theirs: bool,
    /// Keys already in `.ssh` that could be used instead of making one.
    pub existing: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Server {
    #[serde(flatten)]
    pub entry: Entry,
    /// The key file is where the entry says.
    pub key_found: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Overview {
    pub tools: Tools,
    pub github: Github,
    pub servers: Vec<Server>,
    /// The SSH config file.
    pub config: String,
}

/// A server as the Add server form sends it.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ServerForm {
    pub name: String,
    pub host_name: String,
    pub user: String,
    pub port: u16,
    /// The PEM file the user picked.
    pub pem: String,
    /// Copy it to `.ssh\keys\<name>.pem` (the default), or use it where it is.
    pub copy: bool,
}

/// How a connection test went.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase", tag = "result")]
pub enum Test {
    /// It connected. For GitHub, the account the key belongs to.
    Connected {
        account: Option<String>,
    },
    /// The first connection: the server's key, for the user to check before trusting it.
    /// For GitHub, whether it matches GitHub's published fingerprints.
    NeedsTrust {
        host: String,
        fingerprints: Vec<String>,
        published: Option<bool>,
    },
    Failed {
        message: String,
    },
}

/// The user's `.ssh` folder and what Handyman does in it.
pub struct SshHelper {
    dir: PathBuf,
}

impl SshHelper {
    pub fn new(dir: PathBuf) -> Self {
        SshHelper { dir }
    }

    /// `%USERPROFILE%\.ssh`.
    pub fn for_this_user() -> Option<Self> {
        let home = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME"))?;
        Some(Self::new(PathBuf::from(home).join(".ssh")))
    }

    fn config_path(&self) -> PathBuf {
        self.dir.join("config")
    }

    fn read_config(&self) -> Result<String, String> {
        match std::fs::read_to_string(self.config_path()) {
            Ok(text) => Ok(text),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(String::new()),
            Err(error) => Err(format!("The SSH config couldn't be read: {error}")),
        }
    }

    /// Writes the config, after saving a copy of the old one in `.ssh\handyman-backups`.
    fn write_config(&self, text: &str) -> Result<(), String> {
        std::fs::create_dir_all(&self.dir).map_err(|error| format!("The .ssh folder couldn't be made: {error}"))?;
        let path = self.config_path();
        if path.exists() {
            let backups = self.dir.join("handyman-backups");
            std::fs::create_dir_all(&backups).map_err(|error| format!("The config couldn't be backed up: {error}"))?;
            let stamp = jiff::Timestamp::now().strftime("%Y%m%d-%H%M%S").to_string();
            std::fs::copy(&path, backups.join(format!("config-{stamp}")))
                .map_err(|error| format!("The config couldn't be backed up: {error}"))?;
            prune(&backups);
        }
        std::fs::write(&path, text).map_err(|error| format!("The SSH config couldn't be saved: {error}"))
    }

    /// A path as the config writes it: under `.ssh` as `~/.ssh/…`, else in full with `/`.
    fn config_path_of(&self, path: &Path) -> String {
        match path.strip_prefix(&self.dir) {
            Ok(inside) => format!("~/.ssh/{}", inside.to_string_lossy().replace('\\', "/")),
            Err(_) => path.to_string_lossy().replace('\\', "/"),
        }
    }

    /// A path from the config, as a real path.
    fn real_path(&self, written: &str) -> PathBuf {
        match written
            .strip_prefix("~/.ssh/")
            .or_else(|| written.strip_prefix("~\\.ssh\\"))
        {
            Some(inside) => self.dir.join(inside.replace('/', std::path::MAIN_SEPARATOR_STR)),
            None => PathBuf::from(written),
        }
    }

    /// Everything the screen shows.
    pub fn overview(&self) -> Result<Overview, String> {
        let text = self.read_config()?;
        let key = config::github_key(&text).and_then(|written| self.key(&self.real_path(&written)));
        let theirs = config::has_github(&text) && config::github_key(&text).is_none();
        let servers = config::servers(&text)
            .into_iter()
            .map(|entry| Server {
                key_found: self.real_path(&entry.identity_file).is_file(),
                entry,
            })
            .collect();
        Ok(Overview {
            tools: tools_now(),
            github: Github {
                key,
                theirs,
                existing: self.existing_keys(),
            },
            servers,
            config: self.config_path().to_string_lossy().into_owned(),
        })
    }

    /// Private keys in `.ssh` that have a `.pub` beside them.
    fn existing_keys(&self) -> Vec<String> {
        let Ok(read) = std::fs::read_dir(&self.dir) else {
            return Vec::new();
        };
        let mut keys: Vec<String> = read
            .flatten()
            .map(|entry| entry.path())
            .filter(|path| path.is_file() && path.extension().is_none())
            .filter(|path| path.with_extension("pub").is_file())
            .map(|path| path.to_string_lossy().into_owned())
            .collect();
        keys.sort();
        keys
    }

    /// A key's public half, fingerprint and picture.
    fn key(&self, private: &Path) -> Option<Key> {
        let public = private.with_extension("pub");
        let public_key = std::fs::read_to_string(&public).ok()?.trim().to_string();
        let shown = tools::run(
            openssh("ssh-keygen"),
            &[OsStrRef::str("-lvf"), OsStrRef::path(&public)],
            None,
            TOOL_LIMIT,
        )
        .ok();
        let (fingerprint, art) = match shown {
            Some(out) if out.ok => (
                out.stdout
                    .lines()
                    .next()
                    .and_then(output::fingerprint)
                    .map(|(kind, print)| format!("{kind} {print}"))
                    .unwrap_or_default(),
                output::randomart(&out.stdout),
            ),
            _ => (String::new(), String::new()),
        };
        Some(Key {
            path: private.to_string_lossy().into_owned(),
            public_key,
            fingerprint,
            art,
        })
    }

    /// Makes a GitHub key, `id_ed25519_github`, and points `github.com` at it.
    pub fn github_create(&self, email: &str, passphrase: &str) -> Result<Key, String> {
        let email = email.trim();
        if !email.contains('@') || email.contains(char::is_whitespace) {
            return Err("Type the email address of your GitHub account.".into());
        }
        let text = self.read_config()?;
        let updated = config::put_github(&text, &format!("~/.ssh/{GITHUB_KEY}"))?;
        let path = self.dir.join(GITHUB_KEY);
        if path.exists() || path.with_extension("pub").exists() {
            return Err(format!(
                "A key called {GITHUB_KEY} is already in your .ssh folder. Use it, or move it away to make a new one."
            ));
        }
        std::fs::create_dir_all(&self.dir).map_err(|error| format!("The .ssh folder couldn't be made: {error}"))?;
        let made = tools::run(
            openssh("ssh-keygen"),
            &[
                OsStrRef::str("-q"),
                OsStrRef::str("-t"),
                OsStrRef::str("ed25519"),
                OsStrRef::str("-C"),
                OsStrRef::str(email),
                OsStrRef::str("-f"),
                OsStrRef::path(&path),
                OsStrRef::str("-N"),
                OsStrRef::str(passphrase),
            ],
            None,
            TOOL_LIMIT,
        )
        .map_err(|error| no_openssh(&error))?;
        if !made.ok {
            return Err(format!("ssh-keygen couldn't make the key: {}", made.stderr.trim()));
        }
        self.write_config(&updated)?;
        self.key(&path)
            .ok_or_else(|| "The key was made, but its public half couldn't be read.".into())
    }

    /// Points `github.com` at a key that is already in `.ssh`.
    pub fn github_use(&self, private: &str) -> Result<Key, String> {
        let path = PathBuf::from(private);
        if !path.with_extension("pub").is_file() {
            return Err("That key has no .pub file beside it.".into());
        }
        let text = self.read_config()?;
        let updated = config::put_github(&text, &self.config_path_of(&path))?;
        self.write_config(&updated)?;
        self.key(&path)
            .ok_or_else(|| "The key's public half couldn't be read.".into())
    }

    /// Adds a server, or saves changes to the one called `original`.
    pub fn server_save(&self, form: &ServerForm, original: Option<&str>) -> Result<Vec<Server>, String> {
        config::check_name(form.name.trim())?;
        // Editing sends the path as the config writes it, such as ~/.ssh/keys/prod.pem.
        let source = self.real_path(form.pem.trim());
        check_pem(&source)?;
        let name = form.name.trim();
        let key = if form.copy {
            let keys = self.dir.join("keys");
            std::fs::create_dir_all(&keys).map_err(|error| format!("The keys folder couldn't be made: {error}"))?;
            let target = keys.join(format!("{name}.pem"));
            if !same_file(&source, &target) {
                if target.exists() {
                    lock_down(&target, false);
                }
                std::fs::copy(&source, &target).map_err(|error| format!("The PEM file couldn't be copied: {error}"))?;
            }
            target
        } else {
            source
        };
        let entry = Entry {
            name: name.to_string(),
            host_name: form.host_name.trim().to_string(),
            user: form.user.trim().to_string(),
            port: form.port,
            identity_file: self.config_path_of(&key),
        };
        let text = self.read_config()?;
        let updated = config::put(&text, &entry, original)?;
        lock_down(&key, true);
        self.write_config(&updated)?;
        // A renamed server's old copy of the key goes.
        if let Some(old) = original.filter(|old| *old != name) {
            let old_copy = self.dir.join("keys").join(format!("{old}.pem"));
            if form.copy && old_copy.is_file() && !same_file(&old_copy, &key) {
                lock_down(&old_copy, false);
                let _ = std::fs::remove_file(old_copy);
            }
        }
        Ok(self.overview()?.servers)
    }

    /// Takes a server out of the config, and deletes Handyman's copy of its key if asked.
    pub fn server_remove(&self, name: &str, delete_key: bool) -> Result<Vec<Server>, String> {
        let text = self.read_config()?;
        let entry = config::servers(&text).into_iter().find(|entry| entry.name == name);
        let updated = config::remove(&text, name);
        if updated != text {
            self.write_config(&updated)?;
        }
        if let (true, Some(entry)) = (delete_key, entry) {
            let key = self.real_path(&entry.identity_file);
            // Only a copy Handyman made: never a key the user keeps elsewhere.
            if key.starts_with(self.dir.join("keys")) && key.is_file() {
                lock_down(&key, false);
                std::fs::remove_file(&key).map_err(|error| format!("The key copy couldn't be deleted: {error}"))?;
            }
        }
        Ok(self.overview()?.servers)
    }

    /// Where a name connects: the server's host and port, or GitHub's.
    fn address(&self, name: &str) -> Result<(String, u16), String> {
        if name == "github.com" {
            return Ok(("github.com".into(), 22));
        }
        let text = self.read_config()?;
        config::servers(&text)
            .into_iter()
            .find(|entry| entry.name == name)
            .map(|entry| (entry.host_name, entry.port))
            .ok_or_else(|| format!("There's no server called \"{name}\"."))
    }

    fn known_hosts(&self) -> PathBuf {
        self.dir.join("known_hosts")
    }

    /// Whether known_hosts already has the server's key.
    fn known(&self, host: &str, port: u16) -> bool {
        let lookup = if port == 22 {
            host.to_string()
        } else {
            format!("[{host}]:{port}")
        };
        let path = self.known_hosts();
        if !path.is_file() {
            return false;
        }
        tools::run(
            openssh("ssh-keygen"),
            &[
                OsStrRef::str("-F"),
                OsStrRef::str(&lookup),
                OsStrRef::str("-f"),
                OsStrRef::path(&path),
            ],
            None,
            TOOL_LIMIT,
        )
        .is_ok_and(|out| out.ok && !out.stdout.trim().is_empty())
    }

    /// The server's keys as known_hosts lines, and their fingerprints.
    fn scan(&self, host: &str, port: u16) -> Result<(String, Vec<String>), String> {
        let port_text = port.to_string();
        let out = tools::run(
            openssh("ssh-keyscan"),
            &["-T", "10", "-p", &port_text, host],
            None,
            TEST_LIMIT,
        )
        .map_err(|error| no_openssh(&error))?;
        let lines: String = out
            .stdout
            .lines()
            .filter(|line| !line.starts_with('#') && !line.trim().is_empty())
            .map(|line| format!("{line}\n"))
            .collect();
        if lines.is_empty() {
            return Err(output::plain_error(&out.stderr));
        }
        let printed = tools::run(openssh("ssh-keygen"), &["-lf", "-"], Some(&lines), TOOL_LIMIT)
            .map_err(|error| no_openssh(&error))?;
        let mut prints: Vec<String> = printed
            .stdout
            .lines()
            .filter_map(output::fingerprint)
            .map(|(kind, print)| format!("{kind} {print}"))
            .collect();
        prints.sort();
        prints.dedup();
        Ok((lines, prints))
    }

    /// Tests a server, or GitHub with `github.com`. The first time, it asks to trust the
    /// server's key first; GitHub's is trusted when it matches GitHub's published one.
    pub fn test(&self, name: &str) -> Result<Test, String> {
        let (host, port) = self.address(name)?;
        if !self.known(&host, port) {
            let (lines, fingerprints) = match self.scan(&host, port) {
                Ok(found) => found,
                Err(message) => return Ok(Test::Failed { message }),
            };
            let github = name == "github.com";
            let published = github.then(|| {
                fingerprints
                    .iter()
                    .all(|print| output::GITHUB_FINGERPRINTS.iter().any(|known| print.ends_with(known)))
            });
            if published == Some(true) {
                self.remember_host(&lines)?;
            } else {
                return Ok(Test::NeedsTrust {
                    host,
                    fingerprints,
                    published,
                });
            }
        }
        Ok(self.connect(name))
    }

    /// Trusts the server's key, if it is still the one the user saw, then tests it.
    pub fn trust(&self, name: &str, seen: &[String]) -> Result<Test, String> {
        let (host, port) = self.address(name)?;
        let (lines, mut fingerprints) = self.scan(&host, port)?;
        let mut seen = seen.to_vec();
        seen.sort();
        fingerprints.sort();
        if seen != fingerprints {
            return Err("The server's key changed since it was shown, so it wasn't trusted. Test again.".into());
        }
        self.remember_host(&lines)?;
        Ok(self.connect(name))
    }

    fn remember_host(&self, lines: &str) -> Result<(), String> {
        use std::io::Write;
        std::fs::create_dir_all(&self.dir).map_err(|error| format!("The .ssh folder couldn't be made: {error}"))?;
        let path = self.known_hosts();
        let needs_newline = std::fs::read(&path)
            .ok()
            .is_some_and(|bytes| bytes.last().is_some_and(|last| *last != b'\n'));
        let mut file = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&path)
            .map_err(|error| format!("known_hosts couldn't be opened: {error}"))?;
        if needs_newline {
            let _ = file.write_all(b"\n");
        }
        file.write_all(lines.as_bytes())
            .map_err(|error| format!("known_hosts couldn't be saved: {error}"))
    }

    /// Connects with the key, without asking anything, and says how it went.
    fn connect(&self, name: &str) -> Test {
        let github = name == "github.com";
        let target = if github { "git@github.com" } else { name };
        let mut args = vec![
            "-o",
            "BatchMode=yes",
            "-o",
            "ConnectTimeout=10",
            "-o",
            "StrictHostKeyChecking=yes",
        ];
        if github {
            args.push("-T");
        }
        args.push(target);
        if !github {
            args.push("exit");
        }
        let out = match tools::run(openssh("ssh"), &args, None, TEST_LIMIT) {
            Ok(out) => out,
            Err(error) => {
                return Test::Failed {
                    message: no_openssh(&error),
                };
            }
        };
        if github {
            return match output::github_user(&out.said()) {
                Some(account) => Test::Connected { account: Some(account) },
                None => Test::Failed {
                    message: if out.said().to_lowercase().contains("permission denied") {
                        "GitHub doesn't know this key yet. Add it on GitHub's SSH keys page, then test again.".into()
                    } else {
                        output::plain_error(&out.said())
                    },
                },
            };
        }
        if out.ok {
            Test::Connected { account: None }
        } else if out.timed_out {
            Test::Failed {
                message: "The server didn't answer in time. Check the IP and the port.".into(),
            }
        } else {
            Test::Failed {
                message: output::plain_error(&out.said()),
            }
        }
    }

    /// Opens a terminal connected to a server: Windows Terminal, or a console window.
    pub fn open_terminal(&self, name: &str) -> Result<(), String> {
        self.address(name)?;
        let ssh = openssh("ssh");
        let ssh = ssh.to_string_lossy();
        if tools::start_visible("wt.exe", &["new-tab", "--title", name, &ssh, name]).is_ok() {
            return Ok(());
        }
        tools::start_visible("cmd.exe", &["/c", "start", "", &ssh, name])
            .map_err(|error| format!("A terminal couldn't be opened: {error}"))
    }

    /// Opens a terminal that adds the GitHub key to the agent: ssh-add asks for the
    /// passphrase there, so Handyman never sees it.
    pub fn add_to_agent(&self) -> Result<(), String> {
        let text = self.read_config()?;
        let key = config::github_key(&text).ok_or("Set up the GitHub key first.")?;
        let path = self.real_path(&key);
        let add = openssh("ssh-add");
        let (add, path) = (add.to_string_lossy(), path.to_string_lossy());
        if tools::start_visible(
            "wt.exe",
            &["new-tab", "--title", "Add key to the SSH agent", &add, &path],
        )
        .is_ok()
        {
            return Ok(());
        }
        tools::start_visible("cmd.exe", &["/c", "start", "", "cmd", "/k", &add, &path])
            .map_err(|error| format!("A terminal couldn't be opened: {error}"))
    }

    /// The public key, for the clipboard.
    pub fn github_public_key(&self) -> Result<String, String> {
        let text = self.read_config()?;
        let key = config::github_key(&text).ok_or("Set up the GitHub key first.")?;
        std::fs::read_to_string(self.real_path(&key).with_extension("pub"))
            .map(|text| text.trim().to_string())
            .map_err(|error| format!("The public key couldn't be read: {error}"))
    }
}

/// An argument that is either text or a path, for `tools::run`.
enum OsStrRef<'a> {
    Str(&'a str),
    Path(&'a Path),
}

impl<'a> OsStrRef<'a> {
    fn str(text: &'a str) -> Self {
        OsStrRef::Str(text)
    }
    fn path(path: &'a Path) -> Self {
        OsStrRef::Path(path)
    }
}

impl AsRef<std::ffi::OsStr> for OsStrRef<'_> {
    fn as_ref(&self) -> &std::ffi::OsStr {
        match self {
            OsStrRef::Str(text) => text.as_ref(),
            OsStrRef::Path(path) => path.as_os_str(),
        }
    }
}

fn no_openssh(error: &std::io::Error) -> String {
    if error.kind() == std::io::ErrorKind::NotFound {
        "Windows' OpenSSH client isn't installed. Add it in Settings, Apps, Optional features, OpenSSH Client.".into()
    } else {
        format!("SSH couldn't start: {error}")
    }
}

/// Keeps the newest backups.
fn prune(backups: &Path) {
    let Ok(read) = std::fs::read_dir(backups) else {
        return;
    };
    let mut files: Vec<PathBuf> = read
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| {
            path.file_name()
                .is_some_and(|name| name.to_string_lossy().starts_with("config-"))
        })
        .collect();
    files.sort();
    let extra = files.len().saturating_sub(BACKUPS);
    for old in files.into_iter().take(extra) {
        let _ = std::fs::remove_file(old);
    }
}

fn same_file(a: &Path, b: &Path) -> bool {
    match (std::fs::canonicalize(a), std::fs::canonicalize(b)) {
        (Ok(a), Ok(b)) => a == b,
        _ => false,
    }
}

/// Refuses files that aren't a private key SSH can use, with what to do instead.
pub fn check_pem(path: &Path) -> Result<(), String> {
    if path.as_os_str().is_empty() {
        return Err("Pick the server's .pem file.".into());
    }
    let text = std::fs::read(path).map_err(|error| match error.kind() {
        std::io::ErrorKind::NotFound => "That PEM file isn't there anymore.".to_string(),
        _ => format!("The PEM file couldn't be read: {error}"),
    })?;
    let head = String::from_utf8_lossy(&text[..text.len().min(200)]).to_string();
    if head.starts_with("PuTTY-User-Key-File") {
        return Err("This is a PuTTY key (.ppk). Open it in PuTTYgen and use Conversions, Export OpenSSH key, then pick that file.".into());
    }
    if !head.contains("-----BEGIN") || !head.contains("PRIVATE KEY") {
        return Err("That file isn't a private key. A PEM file starts with \"-----BEGIN … PRIVATE KEY-----\".".into());
    }
    if head.contains("ENCRYPTED") {
        return Err(
            "That key has a passphrase. Handyman sets up keys without one; remove it with ssh-keygen -p first.".into(),
        );
    }
    Ok(())
}

/// Locks a key file down so only this user can read it (Windows' version of `chmod 400`),
/// or with `on` false, gives the user full control back so it can be replaced or deleted.
fn lock_down(path: &Path, on: bool) {
    #[cfg(windows)]
    {
        let user = match (std::env::var("USERDOMAIN"), std::env::var("USERNAME")) {
            (Ok(domain), Ok(name)) => format!("{domain}\\{name}"),
            (_, Ok(name)) => name,
            _ => return,
        };
        let path = path.to_string_lossy();
        let grant = if on {
            format!("{user}:(R)")
        } else {
            format!("{user}:(F)")
        };
        let _ = tools::run(
            "icacls.exe",
            &[path.as_ref(), "/inheritance:r", "/grant:r", &grant],
            None,
            TOOL_LIMIT,
        );
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(if on { 0o400 } else { 0o600 }));
    }
}

/// The SSH agent and Git, as they are now.
fn tools_now() -> Tools {
    let openssh_found = tools::found(openssh("ssh").as_os_str());
    let agent = agent_state();
    let git = tools::run("git", &["--version"], None, TOOL_LIMIT).is_ok_and(|out| out.ok);
    let git_uses_windows_ssh = git
        && tools::run(
            "git",
            &["config", "--global", "--get", "core.sshCommand"],
            None,
            TOOL_LIMIT,
        )
        .is_ok_and(|out| out.stdout.to_lowercase().contains("openssh"));
    Tools {
        openssh: openssh_found,
        agent,
        git,
        git_uses_windows_ssh,
    }
}

fn agent_state() -> Agent {
    if !cfg!(windows) {
        return Agent::Missing;
    }
    let Ok(query) = tools::run("sc.exe", &["query", "ssh-agent"], None, TOOL_LIMIT) else {
        return Agent::Missing;
    };
    if !query.ok {
        return Agent::Missing;
    }
    if output::service_running(&query.stdout) {
        return Agent::Running;
    }
    let disabled = tools::run("sc.exe", &["qc", "ssh-agent"], None, TOOL_LIMIT)
        .is_ok_and(|config| output::service_disabled(&config.stdout));
    if disabled { Agent::Disabled } else { Agent::Stopped }
}

/// Turns on Windows' SSH agent and starts it. Needs admin: Windows asks first.
pub fn agent_turn_on() -> Result<(), String> {
    let inner = "Set-Service ssh-agent -StartupType Automatic; Start-Service ssh-agent";
    let outer = format!(
        "try {{ Start-Process powershell -Verb RunAs -Wait -WindowStyle Hidden -ArgumentList '-NoProfile','-Command','{inner}'; exit 0 }} catch {{ exit 1 }}"
    );
    let out = tools::run(
        "powershell.exe",
        &["-NoProfile", "-Command", &outer],
        None,
        Duration::from_secs(120),
    )
    .map_err(|error| format!("PowerShell couldn't start: {error}"))?;
    if !out.ok {
        return Err("Windows didn't allow it. Turning on the SSH agent needs an administrator's yes.".into());
    }
    match agent_state() {
        Agent::Running => Ok(()),
        _ => Err("The SSH agent didn't start. Check Services for \"OpenSSH Authentication Agent\".".into()),
    }
}

/// Sets Git to use Windows' SSH, so the agent's keys work for Git too.
pub fn git_use_windows_ssh() -> Result<(), String> {
    let ssh = openssh("ssh").to_string_lossy().replace('\\', "/");
    let out = tools::run(
        "git",
        &["config", "--global", "core.sshCommand", &ssh],
        None,
        TOOL_LIMIT,
    )
    .map_err(|error| format!("Git couldn't start: {error}"))?;
    if out.ok {
        Ok(())
    } else {
        Err(format!("Git didn't take the setting: {}", out.stderr.trim()))
    }
}

/// Puts text on the clipboard, through Windows' `clip`. For a public key: plain ASCII.
pub fn copy_text(text: &str) -> Result<(), String> {
    let out = tools::run("clip.exe", &[] as &[&str], Some(text), TOOL_LIMIT)
        .map_err(|error| format!("The clipboard couldn't be reached: {error}"))?;
    if out.ok {
        Ok(())
    } else {
        Err("The clipboard couldn't be reached.".into())
    }
}

/// Opens GitHub's "Add new SSH key" page in the default browser.
pub fn open_github_page() -> Result<(), String> {
    tools::start_visible("rundll32.exe", &["url.dll,FileProtocolHandler", GITHUB_NEW_KEY_PAGE])
        .map_err(|error| format!("The browser couldn't be opened: {error}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    const PEM: &str = "-----BEGIN RSA PRIVATE KEY-----\nMIIEow\n-----END RSA PRIVATE KEY-----\n";

    fn form(name: &str, pem: &Path, copy: bool) -> ServerForm {
        ServerForm {
            name: name.into(),
            host_name: "203.0.113.10".into(),
            user: "ubuntu".into(),
            port: 22,
            pem: pem.to_string_lossy().into_owned(),
            copy,
        }
    }

    #[test]
    fn saves_renames_and_removes_a_server() {
        let home = tempfile::tempdir().unwrap();
        let ssh = home.path().join(".ssh");
        let helper = SshHelper::new(ssh.clone());
        let pem = home.path().join("download.pem");
        std::fs::write(&pem, PEM).unwrap();
        std::fs::create_dir_all(&ssh).unwrap();
        std::fs::write(ssh.join("config"), "Host work\n  User me\n").unwrap();

        let servers = helper.server_save(&form("prod", &pem, true), None).unwrap();
        assert_eq!(servers.len(), 1);
        assert_eq!(servers[0].entry.identity_file, "~/.ssh/keys/prod.pem");
        assert!(servers[0].key_found);
        assert!(
            std::fs::read_to_string(ssh.join("config"))
                .unwrap()
                .starts_with("Host work\n  User me\n")
        );
        assert_eq!(std::fs::read_dir(ssh.join("handyman-backups")).unwrap().count(), 1);

        // Renaming moves Handyman's copy of the key with it.
        let copy = ssh.join("keys").join("prod.pem");
        let servers = helper
            .server_save(&form("prod-api", &copy, true), Some("prod"))
            .unwrap();
        assert_eq!(servers[0].entry.name, "prod-api");
        assert!(ssh.join("keys").join("prod-api.pem").is_file());
        assert!(!copy.exists());

        // Used where it is, the path goes in as it is.
        let servers = helper.server_save(&form("lab", &pem, false), None).unwrap();
        assert_eq!(servers[1].entry.identity_file, pem.to_string_lossy().replace('\\', "/"));

        let servers = helper.server_remove("prod-api", true).unwrap();
        assert_eq!(servers.len(), 1);
        assert!(!ssh.join("keys").join("prod-api.pem").exists());
        // A key Handyman didn't copy is never deleted.
        helper.server_remove("lab", true).unwrap();
        assert!(pem.exists());
        assert_eq!(
            std::fs::read_to_string(ssh.join("config")).unwrap(),
            "Host work\n  User me\n"
        );
    }

    #[test]
    fn edits_with_the_path_as_the_config_writes_it() {
        let home = tempfile::tempdir().unwrap();
        let ssh = home.path().join(".ssh");
        let helper = SshHelper::new(ssh.clone());
        let pem = home.path().join("download.pem");
        std::fs::write(&pem, PEM).unwrap();
        helper.server_save(&form("prod", &pem, true), None).unwrap();
        let mut changed = form("prod", Path::new("~/.ssh/keys/prod.pem"), true);
        changed.port = 2222;
        let servers = helper.server_save(&changed, Some("prod")).unwrap();
        assert_eq!(servers[0].entry.port, 2222);
        assert!(servers[0].key_found);
    }

    #[test]
    fn refuses_files_that_arent_keys() {
        let dir = tempfile::tempdir().unwrap();
        let file = |name: &str, text: &str| {
            let path = dir.path().join(name);
            std::fs::write(&path, text).unwrap();
            path
        };
        assert!(check_pem(&file("a.pem", PEM)).is_ok());
        assert!(
            check_pem(&file("b.ppk", "PuTTY-User-Key-File-3: ssh-rsa\n"))
                .unwrap_err()
                .contains("PuTTYgen")
        );
        assert!(
            check_pem(&file("c.pem", "hello"))
                .unwrap_err()
                .contains("isn't a private key")
        );
        assert!(check_pem(&dir.path().join("gone.pem")).is_err());
        let encrypted = "-----BEGIN RSA PRIVATE KEY-----\nProc-Type: 4,ENCRYPTED\n";
        assert!(check_pem(&file("d.pem", encrypted)).unwrap_err().contains("passphrase"));
    }

    #[test]
    fn keeps_ten_backups() {
        let dir = tempfile::tempdir().unwrap();
        for index in 0..14 {
            std::fs::write(dir.path().join(format!("config-2026{index:04}")), "").unwrap();
        }
        prune(dir.path());
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), BACKUPS);
        assert!(dir.path().join("config-20260013").exists());
        assert!(!dir.path().join("config-20260000").exists());
    }

    #[test]
    fn paths_in_the_config() {
        let helper = SshHelper::new(PathBuf::from("/home/sam/.ssh"));
        assert_eq!(
            helper.config_path_of(Path::new("/home/sam/.ssh/keys/a.pem")),
            "~/.ssh/keys/a.pem"
        );
        assert_eq!(
            helper.real_path("~/.ssh/keys/a.pem"),
            PathBuf::from("/home/sam/.ssh/keys/a.pem")
        );
        assert_eq!(helper.real_path("/srv/a.pem"), PathBuf::from("/srv/a.pem"));
    }
}
