//! `%LOCALAPPDATA%\Ohagey\tsf.log`, for finding out what happened.
//!
//! **Never what the user typed.** Lengths, counts and error codes only.
//!
//! Off unless `HKCU\Software\Ohagey\DiagnosticLog` is set, since this runs on
//! the typing path. Read once, so turning it on is seen by applications that
//! start afterwards.

use std::fs::OpenOptions;
use std::io::Write;
use std::os::windows::fs::MetadataExt;
use std::path::PathBuf;
use std::sync::{Once, OnceLock};

use windows::Win32::Foundation::{FILETIME, SYSTEMTIME};
use windows::Win32::Storage::FileSystem::FileTimeToLocalFileTime;
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::System::SystemInformation::GetLocalTime;
use windows::Win32::System::Time::FileTimeToSystemTime;
use windows::Win32::UI::Shell::{FOLDERID_LocalAppData, KF_FLAG_DEFAULT, SHGetKnownFolderPath};
use windows::core::{Result, w};

use crate::{module, registry};

/// Past this the file starts again: the last lines are the interesting ones.
const MAXIMUM_BYTES: u64 = 1 << 20;

#[macro_export]
macro_rules! log {
    ($($what:tt)*) => {
        if $crate::log::enabled() {
            $crate::log::append(&format!($($what)*));
        }
    };
}
pub use log;

pub fn enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        registry::user_dword(w!("Software\\Ohagey"), w!("DiagnosticLog")).is_some_and(|value| value != 0)
    })
}

pub fn append(line: &str) {
    // There is nobody to tell if it does not work.
    let _ = try_append(line);
}

fn try_append(line: &str) -> std::io::Result<()> {
    let path = path()?;
    let mut options = OpenOptions::new();
    options.append(true).create(true);
    if std::fs::metadata(&path).is_ok_and(|file| file.len() > MAXIMUM_BYTES) {
        options = OpenOptions::new();
        options.write(true).create(true).truncate(true);
    }
    // SAFETY: takes nothing.
    let now = unsafe { GetLocalTime() };
    let line = format!(
        "{:02}:{:02}:{:02}.{:03} [{}] {line}\r\n",
        now.wHour,
        now.wMinute,
        now.wSecond,
        now.wMilliseconds,
        std::process::id()
    );
    // In one write: every application with the IME loaded writes here.
    options.open(path)?.write_all(line.as_bytes())
}

/// Asked of the shell and not of the environment, which in a Store application
/// is not where its files go.
fn path() -> Result<PathBuf> {
    // SAFETY: the string is ours to free, and is copied first.
    let local = unsafe {
        let local = SHGetKnownFolderPath(&FOLDERID_LocalAppData, KF_FLAG_DEFAULT, None)?;
        let copy = local.to_hstring();
        CoTaskMemFree(Some(local.as_ptr().cast()));
        copy
    };
    Ok(PathBuf::from(local.to_os_string()).join("Ohagey\\tsf.log"))
}

/// Which build this process runs. Always written, once per process: a DLL is
/// not replaced while it is loaded, so every application may have another one,
/// and nothing on screen tells them apart (decision 0033).
pub fn identify() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        let Ok(path) = module::path() else { return };
        let Ok(file) = std::fs::metadata(&path) else { return };
        let built = local_time(file.last_write_time()).unwrap_or_default();
        append(&format!(
            "module: {}  {} bytes  built {:04}-{:02}-{:02} {:02}:{:02}:{:02}",
            path.display(),
            file.len(),
            built.wYear,
            built.wMonth,
            built.wDay,
            built.wHour,
            built.wMinute,
            built.wSecond
        ));
    });
}

fn local_time(time: u64) -> Result<SYSTEMTIME> {
    let time = FILETIME { dwLowDateTime: time as u32, dwHighDateTime: (time >> 32) as u32 };
    let mut local = FILETIME::default();
    let mut parts = SYSTEMTIME::default();
    // SAFETY: plain values in and out.
    unsafe {
        FileTimeToLocalFileTime(&time, &mut local)?;
        FileTimeToSystemTime(&local, &mut parts)?;
    }
    Ok(parts)
}
