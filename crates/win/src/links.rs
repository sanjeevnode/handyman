//! Shortcut files (`.lnk`), such as a task's icon on the desktop or in the Start menu.

use std::io;
use std::path::Path;

/// A shortcut to save.
#[derive(Debug, Clone, Copy)]
pub struct Link<'a> {
    /// The program it starts. Its own icon is the shortcut's icon.
    pub target: &'a Path,
    /// What it passes the program.
    pub arguments: &'a str,
    /// Shown when the pointer rests on it.
    pub description: &'a str,
    /// The id Windows' taskbar knows it by, so it can be pinned as a button of its own.
    pub app_id: &'a str,
}

/// Saves a shortcut at `path`, in place of any file there. The folder must exist.
pub fn make_link(path: &Path, link: &Link<'_>) -> io::Result<()> {
    #[cfg(windows)]
    return imp::make_link(path, link);
    #[cfg(not(windows))]
    {
        let _ = (path, link);
        Err(io::Error::new(io::ErrorKind::Unsupported, "only on Windows"))
    }
}

#[cfg(windows)]
mod imp {
    use std::io;
    use std::path::Path;

    use windows::Win32::Storage::EnhancedStorage::PKEY_AppUserModel_ID;
    use windows::Win32::System::Com::StructuredStorage::{PROPVARIANT, PropVariantClear};
    use windows::Win32::System::Com::{
        CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize, IPersistFile,
    };
    use windows::Win32::System::Variant::VT_LPWSTR;
    use windows::Win32::UI::Shell::PropertiesSystem::IPropertyStore;
    use windows::Win32::UI::Shell::{IShellLinkW, SHStrDupW, ShellLink};
    use windows::core::{HSTRING, Interface};

    use super::Link;

    pub fn make_link(path: &Path, link: &Link<'_>) -> io::Result<()> {
        // A thread of its own, so COM can be set up for it whatever the caller's thread uses.
        std::thread::scope(|scope| {
            scope
                .spawn(|| {
                    // SAFETY: called once on this new thread, and undone below only if it worked.
                    let started = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok();
                    let made = save(path, link).map_err(|error| io::Error::other(error.message()));
                    if started {
                        // SAFETY: matches the successful CoInitializeEx on this thread.
                        unsafe { CoUninitialize() };
                    }
                    made
                })
                .join()
                .map_err(|_| io::Error::other("making the shortcut stopped unexpectedly"))?
        })
    }

    fn save(path: &Path, link: &Link<'_>) -> windows::core::Result<()> {
        // SAFETY: COM is set up on this thread; every string passed lives until its call
        // returns, and the PROPVARIANT owns the copy SHStrDupW made until it is cleared.
        unsafe {
            let shell: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
            let target = HSTRING::from(link.target.as_os_str());
            shell.SetPath(&target)?;
            shell.SetArguments(&HSTRING::from(link.arguments))?;
            shell.SetDescription(&HSTRING::from(link.description))?;
            shell.SetIconLocation(&target, 0)?;
            if let Some(folder) = link.target.parent() {
                shell.SetWorkingDirectory(&HSTRING::from(folder.as_os_str()))?;
            }

            let properties: IPropertyStore = shell.cast()?;
            let mut value = PROPVARIANT::default();
            let text = SHStrDupW(&HSTRING::from(link.app_id))?;
            (*value.Anonymous.Anonymous).vt = VT_LPWSTR;
            (*value.Anonymous.Anonymous).Anonymous.pwszVal = text;
            let set = properties
                .SetValue(&PKEY_AppUserModel_ID, &value)
                .and_then(|()| properties.Commit());
            let _ = PropVariantClear(&mut value);
            set?;

            let file: IPersistFile = shell.cast()?;
            file.Save(&HSTRING::from(path.as_os_str()), true)
        }
    }
}
