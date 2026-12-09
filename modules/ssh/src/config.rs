//! The SSH config file, `%USERPROFILE%\.ssh\config`. Handyman only changes its own
//! entries, each between two marker comments; everything else stays exactly as it was.

use serde::{Deserialize, Serialize};

const BEGIN: &str = "# Handyman: ";
const END: &str = "# End Handyman: ";

/// One server Handyman added: `ssh <name>` connects to it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    /// The short name, such as "prod-api". Also the `Host` line.
    pub name: String,
    /// The IP or host name.
    pub host_name: String,
    pub user: String,
    pub port: u16,
    /// The key, as written in the config: `~/.ssh/keys/prod-api.pem` or a full path.
    pub identity_file: String,
}

impl Entry {
    /// The lines Handyman writes for it, markers included.
    pub fn lines(&self) -> String {
        format!(
            "{BEGIN}{name}\nHost {name}\n  HostName {host}\n  User {user}\n  Port {port}\n  IdentityFile {key}\n  IdentitiesOnly yes\n{END}{name}\n",
            name = self.name,
            host = self.host_name,
            user = self.user,
            port = self.port,
            key = quoted(&self.identity_file),
        )
    }

    /// Checks the fields before anything is written, with words for what is wrong.
    pub fn check(&self) -> Result<(), String> {
        check_name(&self.name)?;
        let host = self.host_name.trim();
        if host.is_empty() {
            return Err("Type the server's IP or host name.".into());
        }
        if !host
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_' | ':'))
        {
            return Err(format!(
                "\"{host}\" isn't an IP or host name: use letters, digits, dots and dashes."
            ));
        }
        let user = self.user.trim();
        if user.is_empty() {
            return Err("Type the user name you sign in with, such as ubuntu.".into());
        }
        if !user
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
        {
            return Err(format!("\"{user}\" isn't a user name the server would know."));
        }
        if self.port == 0 {
            return Err("The port is a number from 1 to 65535. Most servers use 22.".into());
        }
        if self.identity_file.trim().is_empty() || self.identity_file.contains(['\n', '"']) {
            return Err("Pick the server's .pem file.".into());
        }
        Ok(())
    }
}

/// A short name `ssh <name>` can use: letters, digits, dots, dashes and underscores.
pub fn check_name(name: &str) -> Result<(), String> {
    if name.is_empty() {
        return Err("Give the server a short name, such as prod-api.".into());
    }
    if name.len() > 63 {
        return Err("Keep the short name under 64 characters.".into());
    }
    let ok = name
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
        && name.chars().next().is_some_and(|c| c.is_ascii_alphanumeric());
    if !ok {
        return Err(format!(
            "\"{name}\" can't be a short name: start with a letter or digit, and use only letters, digits, dots, dashes and underscores."
        ));
    }
    Ok(())
}

/// A value with spaces goes in quotes.
fn quoted(value: &str) -> String {
    if value.contains(char::is_whitespace) {
        format!("\"{value}\"")
    } else {
        value.to_string()
    }
}

/// A config line as keyword and value: `HostName 1.2.3.4` or `HostName=1.2.3.4`.
fn split(line: &str) -> Option<(String, String)> {
    let line = line.trim();
    if line.is_empty() || line.starts_with('#') {
        return None;
    }
    let at = line.find(|c: char| c.is_whitespace() || c == '=')?;
    let keyword = line[..at].to_ascii_lowercase();
    let value = line[at..]
        .trim_start_matches(|c: char| c.is_whitespace() || c == '=')
        .trim();
    let value = value
        .strip_prefix('"')
        .and_then(|v| v.strip_suffix('"'))
        .unwrap_or(value);
    Some((keyword, value.to_string()))
}

/// Where each of Handyman's entries starts and ends, by line, with its name.
fn blocks(text: &str) -> Vec<(String, usize, usize)> {
    let lines: Vec<&str> = text.lines().collect();
    let mut found = Vec::new();
    let mut index = 0;
    while index < lines.len() {
        if let Some(name) = lines[index].trim().strip_prefix(BEGIN.trim_end()) {
            let name = name.trim().to_string();
            let end_marker = format!("{END}{name}");
            if let Some(offset) = lines[index..].iter().position(|line| line.trim() == end_marker) {
                found.push((name, index, index + offset));
                index += offset + 1;
                continue;
            }
        }
        index += 1;
    }
    found
}

/// Handyman's entries in the file, in order.
pub fn entries(text: &str) -> Vec<Entry> {
    let lines: Vec<&str> = text.lines().collect();
    blocks(text)
        .into_iter()
        .map(|(name, start, end)| {
            let mut entry = Entry {
                name,
                host_name: String::new(),
                user: String::new(),
                port: 22,
                identity_file: String::new(),
            };
            for line in &lines[start + 1..end] {
                match split(line) {
                    Some((keyword, value)) if keyword == "hostname" => entry.host_name = value,
                    Some((keyword, value)) if keyword == "user" => entry.user = value,
                    Some((keyword, value)) if keyword == "port" => entry.port = value.parse().unwrap_or(22),
                    Some((keyword, value)) if keyword == "identityfile" => entry.identity_file = value,
                    _ => {}
                }
            }
            entry
        })
        .collect()
}

/// The `Host` names of entries that aren't Handyman's: the user's own.
pub fn other_hosts(text: &str) -> Vec<String> {
    let ours = blocks(text);
    text.lines()
        .enumerate()
        .filter(|(index, _)| !ours.iter().any(|(_, start, end)| (*start..=*end).contains(index)))
        .filter_map(|(_, line)| split(line))
        .filter(|(keyword, _)| keyword == "host")
        .flat_map(|(_, value)| value.split_whitespace().map(str::to_string).collect::<Vec<_>>())
        .collect()
}

/// The file with `entry` added, or put in place of the entry called `replacing` when
/// editing one. New entries go at the end, after the user's own.
pub fn put(text: &str, entry: &Entry, replacing: Option<&str>) -> Result<String, String> {
    entry.check()?;
    if entry.name.eq_ignore_ascii_case("github.com") {
        return Err("\"github.com\" is kept for your GitHub key. Pick another short name.".into());
    }
    if other_hosts(text)
        .iter()
        .any(|host| host.eq_ignore_ascii_case(&entry.name))
    {
        return Err(format!(
            "Your SSH config already has its own \"Host {}\" entry. Pick another short name, or remove that entry first.",
            entry.name
        ));
    }
    let found = blocks(text);
    let taken = found
        .iter()
        .any(|(name, ..)| name.eq_ignore_ascii_case(&entry.name) && Some(name.as_str()) != replacing);
    if taken {
        return Err(format!("A server called \"{}\" is already set up.", entry.name));
    }
    let block = replacing.and_then(|replacing| found.into_iter().find(|(name, ..)| name == replacing));
    Ok(place(text, block, &entry.lines()))
}

/// `new` in place of `block`, or at the end without one.
fn place(text: &str, block: Option<(String, usize, usize)>, new: &str) -> String {
    if let Some((_, start, end)) = block {
        let lines: Vec<&str> = text.lines().collect();
        let mut out: Vec<String> = lines[..start].iter().map(|line| line.to_string()).collect();
        out.extend(new.lines().map(str::to_string));
        out.extend(lines[end + 1..].iter().map(|line| line.to_string()));
        return joined(out, text);
    }
    let newline = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let mut out = text.trim_end_matches(['\n', '\r']).to_string();
    if !out.is_empty() {
        out.push_str(newline);
        out.push_str(newline);
    }
    out.push_str(&new.replace('\n', newline));
    out
}

/// The file without the entry called `name`, and the blank line before it.
pub fn remove(text: &str, name: &str) -> String {
    let Some((_, start, end)) = blocks(text).into_iter().find(|(found, ..)| found == name) else {
        return text.to_string();
    };
    let lines: Vec<&str> = text.lines().collect();
    let from = if start > 0 && lines[start - 1].trim().is_empty() {
        start - 1
    } else {
        start
    };
    let mut out: Vec<String> = lines[..from].iter().map(|line| line.to_string()).collect();
    out.extend(lines[end + 1..].iter().map(|line| line.to_string()));
    joined(out, text)
}

/// Lines back into a file, keeping its line ending style and a final newline.
fn joined(lines: Vec<String>, original: &str) -> String {
    let newline = if original.contains("\r\n") { "\r\n" } else { "\n" };
    if lines.is_empty() {
        return String::new();
    }
    let mut out = lines.join(newline);
    out.push_str(newline);
    out
}

/// The `Host github.com` entry for a GitHub key, between Handyman's markers.
pub fn github_lines(identity_file: &str) -> String {
    format!(
        "{BEGIN}github.com\nHost github.com\n  HostName github.com\n  User git\n  IdentityFile {key}\n  IdentitiesOnly yes\n{END}github.com\n",
        key = quoted(identity_file)
    )
}

/// The file with Handyman's GitHub entry added or replaced. Refused when the user has
/// their own `Host github.com` entry: theirs stays, and Handyman says so.
pub fn put_github(text: &str, identity_file: &str) -> Result<String, String> {
    if other_hosts(text)
        .iter()
        .any(|host| host.eq_ignore_ascii_case("github.com"))
    {
        return Err(
            "Your SSH config already has its own \"Host github.com\" entry, so Handyman left it as it is.".into(),
        );
    }
    if identity_file.contains(['\n', '"']) {
        return Err("That key file can't be written into the SSH config.".into());
    }
    let block = blocks(text).into_iter().find(|(name, ..)| name == "github.com");
    Ok(place(text, block, &github_lines(identity_file)))
}

/// The key file of Handyman's GitHub entry, if it has one.
pub fn github_key(text: &str) -> Option<String> {
    let lines: Vec<&str> = text.lines().collect();
    let (_, start, end) = blocks(text).into_iter().find(|(name, ..)| name == "github.com")?;
    lines[start + 1..end]
        .iter()
        .filter_map(|line| split(line))
        .find(|(keyword, _)| keyword == "identityfile")
        .map(|(_, value)| value)
}

/// Whether some entry, the user's or Handyman's, is for github.com.
pub fn has_github(text: &str) -> bool {
    text.lines()
        .filter_map(split)
        .filter(|(keyword, _)| keyword == "host")
        .any(|(_, value)| {
            value
                .split_whitespace()
                .any(|host| host.eq_ignore_ascii_case("github.com"))
        })
}

/// Server entries in Handyman's blocks, less the GitHub one.
pub fn servers(text: &str) -> Vec<Entry> {
    entries(text)
        .into_iter()
        .filter(|entry| entry.name != "github.com")
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn server(name: &str) -> Entry {
        Entry {
            name: name.into(),
            host_name: "203.0.113.10".into(),
            user: "ubuntu".into(),
            port: 22,
            identity_file: format!("~/.ssh/keys/{name}.pem"),
        }
    }

    const MINE: &str = "# my own settings\nHost *\n  ServerAliveInterval 60\n\nHost work\n  HostName 10.0.0.5\n  User me\nInclude ~/.ssh/more\n";

    #[test]
    fn adds_at_the_end_and_keeps_everything_else() {
        let out = put(MINE, &server("prod-api"), None).unwrap();
        assert!(out.starts_with(MINE.trim_end()));
        assert!(out.ends_with("# End Handyman: prod-api\n"));
        assert!(out.contains("Host prod-api\n  HostName 203.0.113.10\n  User ubuntu\n  Port 22\n  IdentityFile ~/.ssh/keys/prod-api.pem\n  IdentitiesOnly yes\n"));
        assert_eq!(entries(&out), vec![server("prod-api")]);
        assert_eq!(remove(&out, "prod-api"), MINE);
    }

    #[test]
    fn edits_in_place_and_renames() {
        let one = put(MINE, &server("a"), None).unwrap();
        let two = put(&one, &server("b"), None).unwrap();
        let mut changed = server("a2");
        changed.port = 2222;
        let out = put(&two, &changed, Some("a")).unwrap();
        let names: Vec<String> = entries(&out).into_iter().map(|entry| entry.name).collect();
        assert_eq!(names, ["a2", "b"]);
        assert_eq!(entries(&out)[0].port, 2222);
        assert!(out.starts_with(MINE.trim_end()));
    }

    #[test]
    fn refuses_names_already_used() {
        let one = put("", &server("prod"), None).unwrap();
        assert!(put(&one, &server("prod"), None).unwrap_err().contains("already set up"));
        assert!(put(&one, &server("PROD"), None).is_err());
        assert!(put(MINE, &server("work"), None).unwrap_err().contains("its own"));
        assert!(put(MINE, &server("github.com"), None).is_err());
        // Saving an entry under its own name is an edit, not a clash.
        assert!(put(&one, &server("prod"), Some("prod")).is_ok());
    }

    #[test]
    fn checks_fields() {
        for bad in ["", "-x", "two words", "a/b", "*"] {
            assert!(put("", &server(bad), None).is_err(), "{bad}");
        }
        let mut entry = server("ok");
        entry.host_name = "1.2.3.4; rm".into();
        assert!(entry.check().is_err());
        entry.host_name = "2001:db8::1".into();
        assert!(entry.check().is_ok());
        entry.port = 0;
        assert!(entry.check().is_err());
    }

    #[test]
    fn quotes_paths_with_spaces_and_reads_them_back() {
        let mut entry = server("lab");
        entry.identity_file = "C:/Users/Sam Lee/keys/lab.pem".into();
        let out = put("", &entry, None).unwrap();
        assert!(out.contains("IdentityFile \"C:/Users/Sam Lee/keys/lab.pem\""));
        assert_eq!(entries(&out)[0].identity_file, "C:/Users/Sam Lee/keys/lab.pem");
    }

    #[test]
    fn keeps_windows_line_endings() {
        let text = "Host work\r\n  User me\r\n";
        let out = put(text, &server("x"), None).unwrap();
        assert!(!out.replace("\r\n", "").contains('\n'));
        assert_eq!(remove(&out, "x"), text);
    }

    #[test]
    fn github_entry() {
        let out = put_github(MINE, "~/.ssh/id_ed25519_github").unwrap();
        assert!(has_github(&out));
        assert_eq!(github_key(&out).as_deref(), Some("~/.ssh/id_ed25519_github"));
        assert!(servers(&out).is_empty());
        let again = put_github(&out, "~/.ssh/id_other").unwrap();
        assert_eq!(again.matches("Host github.com").count(), 1);
        let theirs = "Host github.com\n  IdentityFile ~/.ssh/id_rsa\n";
        assert!(put_github(theirs, "~/.ssh/x").is_err());
        assert!(has_github(theirs));
        assert_eq!(github_key(theirs), None);
    }

    #[test]
    fn a_marker_without_its_end_is_left_alone() {
        let text = "# Handyman: broken\nHost broken\n  User x\n";
        assert!(entries(text).is_empty());
        assert_eq!(other_hosts(text), ["broken"]);
        assert_eq!(remove(text, "broken"), text);
    }
}
