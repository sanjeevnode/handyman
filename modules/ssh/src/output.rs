//! Reading what `ssh`, `ssh-keygen` and `ssh-keyscan` print, and saying it in plain words.

/// GitHub's published host key fingerprints
/// (docs.github.com, "GitHub's SSH key fingerprints").
pub const GITHUB_FINGERPRINTS: &[&str] = &[
    "SHA256:+DiY3wvvV6TuJJhbpZisF/zLDA0zPMSvHdkr4UvCOqU",
    "SHA256:p2QAMXNIC1TJYWeIOttrVc98/R1BUFWu3/LiyKgUfQM",
    "SHA256:uNiVztksCsDhcc0u9e8BujQXVUpKZIDTMczCvj3tD2s",
];

/// The GitHub account a key signed in as: "Hi octocat! You've successfully authenticated…".
pub fn github_user(said: &str) -> Option<String> {
    let line = said.lines().find(|line| line.contains("successfully authenticated"))?;
    let name = line.trim().strip_prefix("Hi ")?.split('!').next()?.trim();
    (!name.is_empty()).then(|| name.to_string())
}

/// One fingerprint from `ssh-keygen -l`: "256 SHA256:abc… comment (ED25519)" becomes
/// ("ED25519", "SHA256:abc…").
pub fn fingerprint(line: &str) -> Option<(String, String)> {
    let mut words = line.split_whitespace();
    let _bits = words.next()?;
    let print = words.next()?;
    if !print.starts_with("SHA256:") {
        return None;
    }
    let kind = line
        .rsplit_once('(')
        .and_then(|(_, kind)| kind.strip_suffix(')'))
        .unwrap_or("KEY")
        .to_string();
    Some((kind, print.to_string()))
}

/// The picture `ssh-keygen -lv` draws for a key, its "randomart": the lines from the
/// first "+--" to the last.
pub fn randomart(said: &str) -> String {
    let lines: Vec<&str> = said.lines().collect();
    let Some(first) = lines.iter().position(|line| line.starts_with('+')) else {
        return String::new();
    };
    let last = lines.iter().rposition(|line| line.starts_with('+')).unwrap_or(first);
    lines[first..=last].join("\n")
}

/// What went wrong connecting, in plain words, from what `ssh` printed.
pub fn plain_error(said: &str) -> String {
    let lower = said.to_lowercase();
    let says = |words: &str| lower.contains(words);
    if says("could not resolve hostname") || says("no such host is known") {
        "The host name wasn't found. Check it for typos, or use the IP address.".into()
    } else if says("connection timed out") || says("operation timed out") {
        "The server didn't answer. Check the IP, the port, and that the server's firewall lets you in.".into()
    } else if says("connection refused") {
        "The server refused the connection on that port. Check the port: most servers use 22.".into()
    } else if says("unprotected private key file") || says("bad permissions") {
        "Windows lets other accounts read the key file, so SSH won't use it. Save the server again and Handyman locks it down.".into()
    } else if says("host key verification failed") || says("remote host identification has changed") {
        "The server's key isn't the one you trusted before. If the server was rebuilt, remove its old line from known_hosts; otherwise don't connect.".into()
    } else if says("permission denied") {
        "The server turned the key down. Check the user name and that this is the server's key.".into()
    } else if (says("no such file") && says("identity")) || says("load key") {
        "SSH couldn't read the key file. Check that it is still where the server's settings say.".into()
    } else if says("network is unreachable") || says("no route to host") {
        "The server can't be reached from this network. If it needs a VPN, connect it first.".into()
    } else {
        let last = said
            .lines()
            .rev()
            .find(|line| !line.trim().is_empty())
            .unwrap_or("")
            .trim();
        if last.is_empty() {
            "SSH stopped without saying why.".into()
        } else {
            format!("SSH said: {last}")
        }
    }
}

/// Whether `sc query` says a service is running.
pub fn service_running(said: &str) -> bool {
    said.lines()
        .any(|line| line.trim_start().starts_with("STATE") && line.contains("RUNNING"))
}

/// Whether `sc qc` says a service is disabled.
pub fn service_disabled(said: &str) -> bool {
    said.lines()
        .any(|line| line.trim_start().starts_with("START_TYPE") && line.contains("DISABLED"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_github_greeting() {
        let said = "Hi octo-cat! You've successfully authenticated, but GitHub does not provide shell access.\n";
        assert_eq!(github_user(said).as_deref(), Some("octo-cat"));
        assert_eq!(github_user("git@github.com: Permission denied (publickey)."), None);
    }

    #[test]
    fn reads_fingerprints_and_art() {
        let said = "256 SHA256:+DiY3wvvV6TuJJhbpZisF/zLDA0zPMSvHdkr4UvCOqU github.com (ED25519)\n+--[ED25519 256]--+\n|   .o.           |\n+----[SHA256]-----+\n";
        let (kind, print) = fingerprint(said.lines().next().unwrap()).unwrap();
        assert_eq!(kind, "ED25519");
        assert!(GITHUB_FINGERPRINTS.contains(&print.as_str()));
        assert_eq!(randomart(said).lines().count(), 3);
        assert_eq!(fingerprint("# a comment"), None);
    }

    #[test]
    fn errors_in_plain_words() {
        assert!(
            plain_error("ssh: Could not resolve hostname prod: No such host is known.").starts_with("The host name")
        );
        assert!(plain_error("ubuntu@1.2.3.4: Permission denied (publickey).").contains("turned the key down"));
        assert!(plain_error("Load key \"k.pem\": bad permissions").contains("other accounts"));
        assert!(plain_error("connect to host 1.2.3.4 port 22: Connection timed out").contains("didn't answer"));
        assert_eq!(plain_error("something new\n"), "SSH said: something new");
    }

    #[test]
    fn reads_service_state() {
        let query = "SERVICE_NAME: ssh-agent\n        TYPE               : 10  WIN32_OWN_PROCESS\n        STATE              : 4  RUNNING\n";
        assert!(service_running(query));
        assert!(!service_running("        STATE              : 1  STOPPED\n"));
        assert!(service_disabled("        START_TYPE         : 4   DISABLED\n"));
    }
}
