//! The app's log: a line for each run and for anything that went wrong, to help with a bug
//! report. It stays small: past 1 MB the file starts again, and the one before is kept
//! beside it as `handyman.old.log`. Export diagnostics in Settings saves both.
//!
//! Lines come through the `log` crate, so warnings from the libraries Handyman uses land
//! here too. Handyman's own lines are kept from Info up; other libraries' from Warn up.

use std::fs::{File, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use jiff::ZonedDateTime as Zoned;
use log::{Level, LevelFilter, Metadata, Record};

/// Past this size the log starts again.
const LARGEST: u64 = 1024 * 1024;

const FILE: &str = "handyman.log";
const OLD_FILE: &str = "handyman.old.log";

struct FileLog {
    folder: PathBuf,
    file: Mutex<Option<File>>,
}

impl FileLog {
    fn open(&self) -> io::Result<File> {
        OpenOptions::new()
            .create(true)
            .append(true)
            .open(self.folder.join(FILE))
    }

    fn write(&self, line: &str) -> io::Result<()> {
        let mut file = self.file.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        if file.is_none() {
            *file = Some(self.open()?);
        }
        let open = file.as_mut().expect("opened above");
        open.write_all(line.as_bytes())?;
        if open.metadata()?.len() > LARGEST {
            *file = None;
            std::fs::rename(self.folder.join(FILE), self.folder.join(OLD_FILE))?;
        }
        Ok(())
    }
}

fn wanted(metadata: &Metadata<'_>) -> bool {
    let own = metadata.target().starts_with("handyman");
    metadata.level() <= if own { Level::Info } else { Level::Warn }
}

impl log::Log for FileLog {
    fn enabled(&self, metadata: &Metadata<'_>) -> bool {
        wanted(metadata)
    }

    fn log(&self, record: &Record<'_>) {
        if !wanted(record.metadata()) {
            return;
        }
        let line = line(
            &Zoned::now(),
            record.level(),
            record.target(),
            &record.args().to_string(),
        );
        // A log that can't be written mustn't stop the app.
        let _ = self.write(&line);
    }

    fn flush(&self) {}
}

/// One line of the log: local time, level, where it came from unless it is Handyman, and
/// the message on one line.
fn line(at: &Zoned, level: Level, target: &str, message: &str) -> String {
    let from = if target.starts_with("handyman") {
        String::new()
    } else {
        format!("[{target}] ")
    };
    let message = message.replace(['\r', '\n'], " ");
    format!("{} {level:<5} {from}{message}\n", at.strftime("%Y-%m-%d %H:%M:%S %:z"))
}

/// Starts the log in `folder`. Lines logged before this, or if it can't start, go nowhere.
pub fn start(folder: &Path) {
    if std::fs::create_dir_all(folder).is_err() {
        return;
    }
    let logger = FileLog {
        folder: folder.to_path_buf(),
        file: Mutex::new(None),
    };
    if log::set_boxed_logger(Box::new(logger)).is_ok() {
        log::set_max_level(LevelFilter::Info);
    }
}

/// The newest `most` bytes of the log, the older file first. Cut at a line's start.
pub fn read(folder: &Path, most: u64) -> String {
    let mut text = String::new();
    for name in [OLD_FILE, FILE] {
        text.push_str(&tail(&folder.join(name), most).unwrap_or_default());
    }
    if text.len() as u64 > most {
        let cut = text.len() - most as usize;
        // Just past a line break, which is always a character's start.
        let start = text.as_bytes()[cut..]
            .iter()
            .position(|byte| *byte == b'\n')
            .map_or(text.len(), |at| cut + at + 1);
        text.drain(..start);
    }
    text
}

fn tail(path: &Path, most: u64) -> io::Result<String> {
    let mut file = File::open(path)?;
    let size = file.metadata()?.len();
    file.seek(SeekFrom::Start(size.saturating_sub(most)))?;
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes)?;
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn logger(folder: &Path) -> FileLog {
        FileLog {
            folder: folder.to_path_buf(),
            file: Mutex::new(None),
        }
    }

    #[test]
    fn a_line_has_the_time_level_source_and_message() {
        let at: Zoned = "2026-12-09T14:03:05+05:30[Asia/Kolkata]".parse().unwrap();
        assert_eq!(
            line(&at, Level::Info, "handyman::worker", "Ran \"Clear Temp\":\ndone"),
            "2026-12-09 14:03:05 +05:30 INFO  Ran \"Clear Temp\": done\n"
        );
        assert_eq!(
            line(&at, Level::Warn, "tao::platform", "slow"),
            "2026-12-09 14:03:05 +05:30 WARN  [tao::platform] slow\n"
        );
    }

    #[test]
    fn handymans_lines_from_info_and_others_from_warn() {
        let meta = |level, target| Metadata::builder().level(level).target(target).build();
        assert!(wanted(&meta(Level::Info, "handyman")));
        assert!(!wanted(&meta(Level::Debug, "handyman::clock")));
        assert!(!wanted(&meta(Level::Info, "tauri")));
        assert!(wanted(&meta(Level::Warn, "tauri")));
    }

    #[test]
    fn past_the_limit_it_starts_again_and_keeps_the_old_file() {
        let dir = tempfile::tempdir().unwrap();
        let log = logger(dir.path());
        let long = "x".repeat(1000) + "\n";
        for _ in 0..1100 {
            log.write(&long).unwrap();
        }
        log.write("newest\n").unwrap();
        let old = std::fs::metadata(dir.path().join(OLD_FILE)).unwrap().len();
        assert!(old > LARGEST);
        let now = std::fs::read_to_string(dir.path().join(FILE)).unwrap();
        assert!(now.ends_with("newest\n"));
        assert!(now.len() < 100_000);

        let read = read(dir.path(), 5000);
        assert!(read.len() <= 5000);
        assert!(read.starts_with('x'), "starts on a whole line");
        assert!(read.ends_with("newest\n"));
    }

    #[test]
    fn cutting_never_splits_a_character() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join(FILE), "é".repeat(50) + "\nlast\n").unwrap();
        assert_eq!(read(dir.path(), 21), "last\n");
    }

    #[test]
    fn reading_with_no_log_is_empty() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(read(dir.path(), 1000), "");
    }
}
