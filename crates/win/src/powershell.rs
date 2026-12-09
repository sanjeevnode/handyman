//! Windows PowerShell: handing it a script exactly as written, and starting a program as
//! administrator through it.

use std::path::Path;
use std::time::Duration;

/// The value for PowerShell's `-EncodedCommand`: the script as UTF-16, in base64. Quotes,
/// line breaks and accents reach PowerShell exactly as written.
pub fn powershell_encoded(script: &str) -> String {
    let bytes: Vec<u8> = script.encode_utf16().flat_map(u16::to_le_bytes).collect();
    base64(&bytes)
}

fn base64(bytes: &[u8]) -> String {
    const LETTERS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let n = u32::from(chunk[0]) << 16
            | u32::from(chunk.get(1).copied().unwrap_or(0)) << 8
            | u32::from(chunk.get(2).copied().unwrap_or(0));
        for (i, shift) in [18, 12, 6, 0].into_iter().enumerate() {
            if i <= chunk.len() {
                out.push(LETTERS[(n >> shift & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

/// How a program started as administrator went.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AsAdmin {
    /// It ran, and ended with this exit code.
    Ended(i32),
    /// Windows asked for an administrator's yes and didn't get one.
    Declined,
    /// Nobody answered Windows, or the program was still going, at the time limit. A
    /// program that did start is left to finish.
    TimedOut,
}

/// Windows' code for "the user said no".
const CANCELLED: i32 = 1223;

/// Starts `program` as administrator, after Windows asks the user, and waits for it up to
/// `limit`. No window shows but Windows' own question. Not available on other systems.
pub fn run_as_admin(program: &Path, args: &[&str], limit: Duration) -> std::io::Result<AsAdmin> {
    #[cfg(windows)]
    return imp::run_as_admin(program, args, limit);
    #[cfg(not(windows))]
    {
        let _ = (program, args, limit);
        Err(std::io::Error::new(
            std::io::ErrorKind::Unsupported,
            "running as administrator needs Windows",
        ))
    }
}

/// The script that starts the program as administrator and passes on its exit code.
#[cfg_attr(not(windows), allow(dead_code))]
fn as_admin_script(program: &Path, args: &[&str]) -> String {
    let quoted = |text: &str| text.replace('\'', "''");
    // Start-Process joins its arguments with spaces as given, so each is quoted here.
    let arguments = args
        .iter()
        .map(|arg| format!("\"{}\"", arg.replace('"', "")))
        .collect::<Vec<_>>()
        .join(" ");
    format!(
        "$ErrorActionPreference = 'Stop'\n\
         try {{ $p = Start-Process -FilePath '{program}' -ArgumentList '{arguments}' -Verb RunAs -WindowStyle Hidden -PassThru }} catch {{ exit {CANCELLED} }}\n\
         $null = $p.Handle\n\
         $p.WaitForExit()\n\
         exit $p.ExitCode",
        program = quoted(&program.display().to_string()),
        arguments = quoted(&arguments),
    )
}

#[cfg(windows)]
mod imp {
    use std::os::windows::process::CommandExt;
    use std::path::{Path, PathBuf};
    use std::process::{Command, Stdio};
    use std::time::{Duration, Instant};

    use super::{AsAdmin, CANCELLED, as_admin_script, powershell_encoded};

    pub fn run_as_admin(program: &Path, args: &[&str], limit: Duration) -> std::io::Result<AsAdmin> {
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let system = std::env::var_os("SystemRoot")
            .map_or_else(|| PathBuf::from(r"C:\Windows"), PathBuf::from)
            .join(r"System32\WindowsPowerShell\v1.0\powershell.exe");
        let mut child = Command::new(if system.is_file() {
            system.into_os_string()
        } else {
            "powershell.exe".into()
        })
        .args([
            "-NoLogo",
            "-NoProfile",
            "-NonInteractive",
            "-ExecutionPolicy",
            "Bypass",
            "-EncodedCommand",
            &powershell_encoded(&as_admin_script(program, args)),
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()?;
        let started = Instant::now();
        loop {
            if let Some(status) = child.try_wait()? {
                return Ok(match status.code() {
                    Some(CANCELLED) => AsAdmin::Declined,
                    Some(code) => AsAdmin::Ended(code),
                    None => AsAdmin::Ended(1),
                });
            }
            if started.elapsed() >= limit {
                let _ = child.kill();
                let _ = child.wait();
                return Ok(AsAdmin::TimedOut);
            }
            std::thread::sleep(Duration::from_millis(200));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_matches_the_standard() {
        assert_eq!(base64(b""), "");
        assert_eq!(base64(b"f"), "Zg==");
        assert_eq!(base64(b"fo"), "Zm8=");
        assert_eq!(base64(b"foo"), "Zm9v");
        assert_eq!(base64(b"foobar"), "Zm9vYmFy");
        // PowerShell's own example: "dir" as UTF-16.
        assert_eq!(powershell_encoded("dir"), "ZABpAHIA");
    }

    #[test]
    fn the_admin_script_quotes_paths_with_spaces_and_apostrophes() {
        let script = as_admin_script(
            Path::new(r"C:\Program Files\Handyman\handyman.exe"),
            &["--admin-job", r"C:\Users\Sam O'Neil\AppData\Local\Temp\job.json"],
        );
        assert!(
            script.contains(r"-FilePath 'C:\Program Files\Handyman\handyman.exe'"),
            "{script}"
        );
        assert!(
            script.contains(r#"-ArgumentList '"--admin-job" "C:\Users\Sam O''Neil\AppData\Local\Temp\job.json"'"#),
            "{script}"
        );
        assert!(script.contains("exit 1223"));
    }
}
