//! The web and Windows itself: reading a page for the update check, opening a link in the
//! browser, and Windows' version for a bug report.

use std::io;
use std::time::Duration;

/// The text at `url`, read with Windows' own HTTP client, so the PC's proxy settings and
/// certificates apply. Gives up after `limit`. An answer that isn't a success is an error.
pub fn fetch_text(url: &str, user_agent: &str, limit: Duration) -> io::Result<String> {
    #[cfg(windows)]
    return imp::fetch_text(url, user_agent, limit);
    #[cfg(not(windows))]
    {
        let _ = (url, user_agent, limit);
        Err(io::Error::new(io::ErrorKind::Unsupported, "only on Windows"))
    }
}

/// Opens a web link in the default browser. Only `https://` links are opened.
pub fn open_link(url: &str) -> io::Result<()> {
    if !url.starts_with("https://") || url.chars().any(|c| c.is_whitespace() || c == '"') {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "not a web link"));
    }
    #[cfg(windows)]
    return imp::open_link(url);
    #[cfg(not(windows))]
    Err(io::Error::new(io::ErrorKind::Unsupported, "only on Windows"))
}

/// Windows' name and build, such as "Windows 11 24H2 (build 26100.2605)". None elsewhere,
/// or if it can't be read.
pub fn windows_version() -> Option<String> {
    #[cfg(windows)]
    return imp::windows_version();
    #[cfg(not(windows))]
    None
}

#[cfg(windows)]
mod imp {
    use std::io;
    use std::time::{Duration, Instant};

    use windows::Foundation::{AsyncStatus, Uri};
    use windows::Web::Http::HttpClient;
    use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx, CoUninitialize};
    use windows::Win32::System::Registry::{HKEY_LOCAL_MACHINE, RRF_RT_REG_DWORD, RRF_RT_REG_SZ, RegGetValueW};
    use windows::Win32::UI::Shell::ShellExecuteW;
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
    use windows::core::{HSTRING, PCWSTR, h};

    fn failed(error: windows::core::Error) -> io::Error {
        io::Error::other(error.message())
    }

    pub fn fetch_text(url: &str, user_agent: &str, limit: Duration) -> io::Result<String> {
        let (url, user_agent) = (url.to_owned(), user_agent.to_owned());
        // A thread of its own, so Windows' runtime can be set up for it and nothing else.
        std::thread::spawn(move || {
            // SAFETY: called once on this new thread, and undone below only if it worked.
            let started = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok();
            let text = fetch(&url, &user_agent, limit);
            if started {
                // SAFETY: matches the successful CoInitializeEx on this thread.
                unsafe { CoUninitialize() };
            }
            text
        })
        .join()
        .map_err(|_| io::Error::other("the check stopped unexpectedly"))?
    }

    fn fetch(url: &str, user_agent: &str, limit: Duration) -> io::Result<String> {
        let client = HttpClient::new().map_err(failed)?;
        let headers = client.DefaultRequestHeaders().map_err(failed)?;
        headers
            .UserAgent()
            .and_then(|agent| agent.TryParseAdd(&HSTRING::from(user_agent)))
            .map_err(failed)?;
        headers
            .Accept()
            .and_then(|accept| accept.TryParseAdd(h!("application/vnd.github+json")))
            .map_err(failed)?;
        let uri = Uri::CreateUri(&HSTRING::from(url)).map_err(failed)?;
        let reading = client.GetStringAsync(&uri).map_err(failed)?;
        let start = Instant::now();
        while reading.Status().map_err(failed)? == AsyncStatus::Started {
            if start.elapsed() >= limit {
                let _ = reading.Cancel();
                return Err(io::Error::new(io::ErrorKind::TimedOut, "no answer in time"));
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        Ok(reading.GetResults().map_err(failed)?.to_string_lossy())
    }

    pub fn open_link(url: &str) -> io::Result<()> {
        // SAFETY: every string lives until the call returns; no window is passed.
        let answer = unsafe {
            ShellExecuteW(
                None,
                h!("open"),
                &HSTRING::from(url),
                PCWSTR::null(),
                PCWSTR::null(),
                SW_SHOWNORMAL,
            )
        };
        // Above 32 means it worked.
        if answer.0 as isize > 32 {
            Ok(())
        } else {
            Err(io::Error::other("Windows couldn't open the browser"))
        }
    }

    const CURRENT_VERSION: &HSTRING = h!(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion");

    fn text_value(name: &HSTRING) -> Option<String> {
        let mut buffer = [0u16; 128];
        let mut bytes = (buffer.len() * 2) as u32;
        // SAFETY: `buffer` holds `bytes` bytes, and Windows writes no more than that.
        let error = unsafe {
            RegGetValueW(
                HKEY_LOCAL_MACHINE,
                CURRENT_VERSION,
                name,
                RRF_RT_REG_SZ,
                None,
                Some(buffer.as_mut_ptr().cast()),
                Some(&mut bytes),
            )
        };
        if error.is_err() {
            return None;
        }
        let length = (bytes as usize / 2).min(buffer.len());
        let text = String::from_utf16_lossy(&buffer[..length]);
        Some(text.trim_end_matches('\0').trim().to_owned()).filter(|text| !text.is_empty())
    }

    fn number_value(name: &HSTRING) -> Option<u32> {
        let mut value = 0u32;
        let mut bytes = 4u32;
        // SAFETY: `value` is four bytes, as RRF_RT_REG_DWORD needs.
        let error = unsafe {
            RegGetValueW(
                HKEY_LOCAL_MACHINE,
                CURRENT_VERSION,
                name,
                RRF_RT_REG_DWORD,
                None,
                Some((&mut value as *mut u32).cast()),
                Some(&mut bytes),
            )
        };
        error.is_ok().then_some(value)
    }

    pub fn windows_version() -> Option<String> {
        let build: u32 = text_value(h!("CurrentBuild"))?.parse().ok()?;
        // Windows 11 still calls itself Windows 10 here; its builds start at 22000.
        let name = if build >= 22000 { "Windows 11" } else { "Windows 10" };
        let release = text_value(h!("DisplayVersion"))
            .map(|release| format!(" {release}"))
            .unwrap_or_default();
        let update = number_value(h!("UBR")).map(|ubr| format!(".{ubr}")).unwrap_or_default();
        Some(format!("{name}{release} (build {build}{update})"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_web_links_are_opened() {
        for url in [
            "file:///C:/Windows/System32/cmd.exe",
            "C:\\evil.exe",
            "https://a b",
            "https://a\"b",
        ] {
            assert_eq!(open_link(url).unwrap_err().kind(), io::ErrorKind::InvalidInput, "{url}");
        }
    }
}
