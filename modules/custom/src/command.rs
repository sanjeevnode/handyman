//! Starting a command, keeping the end of what it printed, and stopping it at its time
//! limit or when the user presses Stop.
//!
//! On Windows, PowerShell is Windows PowerShell (`powershell.exe`) and Command Prompt is
//! `cmd.exe`, both from System32. Off Windows, which only the tests use, both are `sh`.

use std::collections::VecDeque;
use std::io::{BufRead, BufReader, Read};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use handyman_module::StopFlag;

use crate::{RunCommand, Shell};

/// How many lines of output the activity log keeps: the last ones.
pub const KEPT_LINES: usize = 200;

/// A line longer than this is cut into pieces, so output with no line breaks stays small.
const LONGEST_LINE: usize = 4000;

/// PowerShell's XML error output comes as one line, which is read whole up to this size.
const LONGEST_XML_LINE: usize = 1 << 20;

/// How long to wait for the last output after the command has ended. A program it started
/// and left running can hold the output open; that program's output isn't waited for.
const LAST_OUTPUT: Duration = Duration::from_secs(2);

/// How a command ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ended {
    /// It finished by itself, with this exit code.
    Exited(Option<i32>),
    /// It was still going at its time limit, and was stopped.
    TimedOut,
    /// The user pressed Stop.
    Stopped,
}

/// What a command did.
#[derive(Debug)]
pub struct Ran {
    pub ended: Ended,
    /// The last lines it printed, both streams in the order they came.
    pub output: Vec<String>,
    /// Lines before those that weren't kept.
    pub dropped: usize,
}

impl Ran {
    /// The output as the activity log keeps it, saying how many lines went before it.
    pub fn text(&self) -> Option<String> {
        if self.output.is_empty() {
            return None;
        }
        let kept = self.output.join("\n");
        Some(match self.dropped {
            0 => kept,
            1 => format!("(1 earlier line not kept)\n{kept}"),
            n => format!("({n} earlier lines not kept)\n{kept}"),
        })
    }
}

/// The last lines of output.
#[derive(Default)]
struct Tail {
    lines: VecDeque<String>,
    dropped: usize,
}

impl Tail {
    fn push(&mut self, bytes: &[u8]) {
        // Some Windows programs write UTF-16: without its zero bytes, plain text reads fine.
        let text = String::from_utf8_lossy(bytes).replace('\0', "");
        let line = text.trim_start_matches('\u{feff}').trim_end_matches(['\r', '\n']);
        if line == CLIXML_START {
            return;
        }
        match clixml_text(line) {
            Some(lines) => lines.into_iter().for_each(|line| self.keep(line)),
            None => self.keep(line.to_string()),
        }
    }

    fn keep(&mut self, line: String) {
        if self.lines.len() == KEPT_LINES {
            self.lines.pop_front();
            self.dropped += 1;
        }
        self.lines.push_back(line);
    }
}

/// The line Windows PowerShell writes before its errors when it writes them as XML, which
/// it does when started with `-EncodedCommand` and its error output is read by a program.
const CLIXML_START: &str = "#< CLIXML";

/// The text in a line of PowerShell's XML error output, as PowerShell would have shown it,
/// or `None` for any other line. Progress records in it are left out.
fn clixml_text(line: &str) -> Option<Vec<String>> {
    if !line.starts_with("<Objs ") {
        return None;
    }
    let mut text = String::new();
    let mut rest = line;
    while let Some(at) = rest.find("<S S=\"") {
        rest = &rest[at..];
        let (Some(open), Some(close)) = (rest.find('>'), rest.find("</S>")) else {
            break;
        };
        if open < close {
            text.push_str(&rest[open + 1..close]);
        }
        rest = &rest[close + 4..];
    }
    let text = unescape_clixml(&xml_text(&text));
    Some(
        text.lines()
            .map(str::trim_end)
            .filter(|line| !line.is_empty())
            .map(String::from)
            .collect(),
    )
}

/// XML's five escapes, back to the characters.
fn xml_text(text: &str) -> String {
    text.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&amp;", "&")
}

/// PowerShell writes characters XML can't hold, such as line breaks, as `_x000D_`.
fn unescape_clixml(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find("_x") {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        let code = rest
            .get(2..6)
            .filter(|_| rest.as_bytes().get(6) == Some(&b'_'))
            .and_then(|hex| u32::from_str_radix(hex, 16).ok())
            .and_then(char::from_u32);
        match code {
            Some(character) => {
                out.push(character);
                rest = &rest[7..];
            }
            None => {
                out.push_str("_x");
                rest = &rest[2..];
            }
        }
    }
    out.push_str(rest);
    out
}

/// Runs a command in its folder, and waits until it ends, `limit` passes, or `stop` is set.
pub fn run(settings: &RunCommand, folder: &Path, limit: Duration, stop: &StopFlag) -> std::io::Result<Ran> {
    let mut command = command(settings);
    command.current_dir(folder).stdin(Stdio::null());
    if settings.visible {
        show(&mut command);
    } else {
        hide(&mut command);
        command.stdout(Stdio::piped()).stderr(Stdio::piped());
    }
    own_group(&mut command);
    let mut child = command.spawn()?;

    let tail = Arc::new(Mutex::new(Tail::default()));
    let (done, finished) = mpsc::channel();
    let mut readers = 0;
    if let Some(stdout) = child.stdout.take() {
        readers += 1;
        read_lines(stdout, Arc::clone(&tail), done.clone());
    }
    if let Some(stderr) = child.stderr.take() {
        readers += 1;
        read_lines(stderr, Arc::clone(&tail), done.clone());
    }
    drop(done);

    let started = Instant::now();
    let ended = loop {
        if let Some(status) = child.try_wait()? {
            break Ended::Exited(status.code());
        }
        if stop.is_stopped() {
            end_all(&mut child);
            break Ended::Stopped;
        }
        if started.elapsed() >= limit {
            end_all(&mut child);
            break Ended::TimedOut;
        }
        std::thread::sleep(Duration::from_millis(50));
    };

    let deadline = Instant::now() + LAST_OUTPUT;
    for _ in 0..readers {
        let left = deadline.saturating_duration_since(Instant::now());
        if finished.recv_timeout(left).is_err() {
            break;
        }
    }
    let tail = tail.lock().unwrap_or_else(PoisonError::into_inner);
    Ok(Ran {
        ended,
        output: tail.lines.iter().cloned().collect(),
        dropped: tail.dropped,
    })
}

/// Reads a stream line by line into `tail`, and says when it has ended.
fn read_lines(stream: impl Read + Send + 'static, tail: Arc<Mutex<Tail>>, done: mpsc::Sender<()>) {
    std::thread::spawn(move || {
        let mut reader = BufReader::new(stream);
        let mut line = Vec::new();
        loop {
            let buffer = match reader.fill_buf() {
                Ok([]) => break,
                Ok(buffer) => buffer,
                Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
                Err(_) => break,
            };
            let (used, ends) = match buffer.iter().position(|&byte| byte == b'\n') {
                Some(at) => (at + 1, true),
                None => (buffer.len(), false),
            };
            line.extend_from_slice(&buffer[..used]);
            reader.consume(used);
            let longest = if line.starts_with(b"<Objs ") {
                LONGEST_XML_LINE
            } else {
                LONGEST_LINE
            };
            if ends || line.len() >= longest {
                tail.lock().unwrap_or_else(PoisonError::into_inner).push(&line);
                line.clear();
            }
        }
        if !line.is_empty() {
            tail.lock().unwrap_or_else(PoisonError::into_inner).push(&line);
        }
        let _ = done.send(());
    });
}

/// The program to start and its arguments, before the folder and window are set.
#[cfg(windows)]
fn command(settings: &RunCommand) -> Command {
    use std::os::windows::process::CommandExt;

    let system = std::env::var_os("SystemRoot")
        .map_or_else(|| std::path::PathBuf::from(r"C:\Windows"), std::path::PathBuf::from)
        .join("System32");
    match settings.shell {
        Shell::PowerShell => {
            let path = system.join(r"WindowsPowerShell\v1.0\powershell.exe");
            let mut command = Command::new(if path.is_file() {
                path.into_os_string()
            } else {
                "powershell.exe".into()
            });
            // Encoded, so quotes and line breaks in the command reach PowerShell as typed.
            // Output comes back as UTF-8, and progress bars don't fill the log.
            let script = format!(
                "try {{ [Console]::OutputEncoding = New-Object Text.UTF8Encoding $false }} catch {{}}\n\
                 $ProgressPreference = 'SilentlyContinue'\n{}",
                settings.command
            );
            command.args([
                "-NoLogo",
                "-NoProfile",
                "-NonInteractive",
                "-ExecutionPolicy",
                "Bypass",
                "-EncodedCommand",
                &encoded(&script),
            ]);
            command
        }
        Shell::CommandPrompt => {
            let path = system.join("cmd.exe");
            let mut command = Command::new(if path.is_file() {
                path.into_os_string()
            } else {
                "cmd.exe".into()
            });
            // As typed: /s takes the outer quotes off and runs the rest. The code page is
            // UTF-8, so names with accents read right in the log.
            command.raw_arg(format!("/d /s /c \"chcp 65001>nul & {}\"", settings.command));
            command
        }
        Shell::Program => {
            let mut command = Command::new(handyman_safety::expand_vars(&settings.command));
            if let Some(arguments) = settings.arguments.as_deref().filter(|text| !text.trim().is_empty()) {
                // As typed, the way a shortcut's arguments are.
                command.raw_arg(arguments);
            }
            command
        }
    }
}

#[cfg(not(windows))]
fn command(settings: &RunCommand) -> Command {
    match settings.shell {
        Shell::PowerShell | Shell::CommandPrompt => {
            let mut command = Command::new("sh");
            command.arg("-c").arg(&settings.command);
            command
        }
        Shell::Program => {
            let mut command = Command::new(handyman_safety::expand_vars(&settings.command));
            command.args(settings.arguments.as_deref().unwrap_or_default().split_whitespace());
            command
        }
    }
}

/// PowerShell's `-EncodedCommand`: the script as UTF-16, in base64.
#[cfg_attr(not(windows), allow(dead_code))]
fn encoded(script: &str) -> String {
    let bytes: Vec<u8> = script.encode_utf16().flat_map(u16::to_le_bytes).collect();
    base64(&bytes)
}

#[cfg_attr(not(windows), allow(dead_code))]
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

/// No console window flashes up.
fn hide(command: &mut Command) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    #[cfg(not(windows))]
    let _ = command;
}

/// A window of its own, for a command the user wants to watch.
fn show(command: &mut Command) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NEW_CONSOLE: u32 = 0x0000_0010;
        command.creation_flags(CREATE_NEW_CONSOLE);
    }
    #[cfg(not(windows))]
    let _ = command;
}

/// Off Windows, the command gets a process group of its own, so it can be stopped with
/// everything it started.
fn own_group(command: &mut Command) {
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        command.process_group(0);
    }
    #[cfg(not(unix))]
    let _ = command;
}

/// Stops the command and every program it started.
fn end_all(child: &mut Child) {
    let id = child.id().to_string();
    #[cfg(windows)]
    {
        let mut taskkill = Command::new("taskkill");
        taskkill
            .args(["/T", "/F", "/PID", &id])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        hide(&mut taskkill);
        let _ = taskkill.status();
    }
    #[cfg(unix)]
    {
        let _ = Command::new("kill")
            .args(["-KILL", "--", &format!("-{id}")])
            .stderr(Stdio::null())
            .status();
    }
    let _ = child.kill();
    let _ = child.wait();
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
        assert_eq!(encoded("dir"), "ZABpAHIA");
    }

    #[test]
    fn keeps_the_last_lines_and_counts_the_rest() {
        let mut tail = Tail::default();
        for n in 1..=KEPT_LINES + 5 {
            tail.push(format!("{n}\r\n").as_bytes());
        }
        assert_eq!(tail.lines.len(), KEPT_LINES);
        assert_eq!(tail.lines[0], "6");
        assert_eq!(tail.dropped, 5);
    }

    #[test]
    fn powershell_errors_written_as_xml_read_as_text() {
        let mut tail = Tail::default();
        tail.push(b"\xef\xbb\xbfready\r\n");
        tail.push(b"#< CLIXML\r\n");
        tail.push(
            concat!(
                r#"<Objs Version="1.1.0.1" xmlns="http://schemas.microsoft.com/powershell/2004/04">"#,
                r#"<Obj S="progress" RefId="0"><TN RefId="0"><T>System.Management.Automation.PSCustomObject</T></TN>"#,
                r#"<MS><I64 N="SourceId">1</I64><PR N="Record"><AV>Preparing modules for first use.</AV></PR></MS></Obj>"#,
                r#"<S S="Error">Write-Error : went &lt;very&gt; wrong_x000D__x000A_</S>"#,
                r#"<S S="Error">At line:3 char:1_x000D__x000A_</S>"#,
                r#"<S S="Error">_x000D__x000A_</S>"#,
                r#"<S S="Error">    + FullyQualifiedErrorId : snake_x_case_x000D__x000A_</S></Objs>"#,
                "\r\n"
            )
            .as_bytes(),
        );
        assert_eq!(
            Vec::from(tail.lines),
            [
                "ready",
                "Write-Error : went <very> wrong",
                "At line:3 char:1",
                "    + FullyQualifiedErrorId : snake_x_case",
            ]
        );
    }

    #[test]
    fn utf16_output_reads_as_text() {
        let mut tail = Tail::default();
        tail.push(&"ok".encode_utf16().flat_map(u16::to_le_bytes).collect::<Vec<_>>());
        assert_eq!(tail.lines[0], "ok");
    }
}
