//! The conversion engine, a process of its own at the other end of a pipe
//! (decisions 0006, 0007, 0031, 0033).
//!
//! Nothing here fails loudly. Without an engine there are no candidates, and
//! what was typed is still there.

use std::cell::Cell;
use std::fs::{File, OpenOptions};
use std::io::{Error, ErrorKind, Read, Result, Write};
use std::os::windows::fs::OpenOptionsExt;
use std::time::{Duration, Instant};

use ohagey_core::protocol::{Reply, Request, decode};
use windows::Win32::Foundation::{CloseHandle, ERROR_FILE_NOT_FOUND, ERROR_PIPE_BUSY, GetLastError};
use windows::Win32::Storage::FileSystem::{
    FILE_READ_ATTRIBUTES, FILE_READ_DATA, FILE_WRITE_ATTRIBUTES, FILE_WRITE_DATA, SYNCHRONIZE,
};
use windows::Win32::System::Pipes::{NMPWAIT_NOWAIT, WaitNamedPipeW};
use windows::Win32::System::RemoteDesktop::ProcessIdToSessionId;
use windows::Win32::System::Threading::{
    CREATE_NO_WINDOW, CreateProcessW, DETACHED_PROCESS, PROCESS_INFORMATION, STARTUPINFOW,
};
use windows::core::{HSTRING, PCWSTR, PWSTR};

use crate::log::log;
use crate::module;

/// Exactly what the engine grants. The generic rights ask for more, and are
/// refused to Store applications (decision 0031).
const ACCESS: u32 =
    FILE_READ_DATA.0 | FILE_WRITE_DATA.0 | FILE_READ_ATTRIBUTES.0 | FILE_WRITE_ATTRIBUTES.0 | SYNCHRONIZE.0;

/// The same limit as the engine's.
const MAXIMUM_REPLY: usize = 8 << 20;

/// An engine that dies at once must not become a process per key.
const BETWEEN_LAUNCHES: Duration = Duration::from_secs(5);

/// Short, because this is the thread that types. The engine usually needs
/// longer, and then the next conversion finds it.
const AFTER_LAUNCH_MS: u32 = 250;
const WHEN_BUSY_MS: u32 = 1000;

#[derive(Default)]
pub struct Engine {
    /// Out of here while it is in use, so a failure of any kind closes it.
    pipe: Cell<Option<File>>,
    launched: Cell<Option<Instant>>,
    last_id: Cell<u32>,
}

impl Engine {
    pub fn convert(&self, reading: &str, preceding: &str) -> Vec<String> {
        // 0 leaves the number of candidates to the engine (decision 0007).
        match self.ask(&Request::Convert { reading, n_best: 0, preceding }) {
            Some(Reply::Converted(conversion)) => {
                conversion.candidates.into_iter().map(|candidate| candidate.text).collect()
            }
            _ => vec![],
        }
    }

    /// Tells it what the user settled on (decisions 0024, 0025). If this does
    /// not arrive something goes unlearnt; the text is in the document already.
    pub fn commit(&self, reading: &str, text: &str, learn: bool) {
        if !reading.is_empty() && !text.is_empty() {
            self.ask(&Request::Commit { reading, text, learn });
        }
    }

    /// Starts the engine if it is not running, so that it is listening by the
    /// time there is something to convert. Does not wait.
    pub fn warm_up(&self) {
        if is_running().is_ok_and(|running| !running) {
            self.launch();
        }
    }

    /// `None` if there is no engine, or none that makes sense.
    pub fn ask(&self, request: &Request) -> Option<Reply> {
        // An engine that has been replaced leaves a dead pipe behind, which is
        // only noticed by using it.
        self.ask_again(request).or_else(|| self.exchange(self.connect()?, request))
    }

    /// Only on the connection that the last request left open.
    pub fn ask_again(&self, request: &Request) -> Option<Reply> {
        self.exchange(self.pipe.take()?, request)
    }

    fn exchange(&self, mut pipe: File, request: &Request) -> Option<Reply> {
        let id = self.last_id.get().wrapping_add(1).max(1);
        self.last_id.set(id);
        match transfer(&mut pipe, request, id) {
            Ok(reply) => {
                self.pipe.set(Some(pipe));
                Some(reply)
            }
            Err(error) => {
                log!("engine: {:?} ({:?})", error.kind(), error.raw_os_error());
                None
            }
        }
    }

    fn connect(&self) -> Option<File> {
        let name = pipe_name().ok()?;
        let open = || {
            OpenOptions::new()
                .access_mode(ACCESS)
                .share_mode(0)
                .open(std::path::Path::new(&name.to_os_string()))
        };
        let failed = match open() {
            Ok(pipe) => return Some(pipe),
            Err(error) => error,
        };
        let wait = if is(&failed, ERROR_PIPE_BUSY.0) {
            WHEN_BUSY_MS
        } else if is(&failed, ERROR_FILE_NOT_FOUND.0) && self.launch() {
            AFTER_LAUNCH_MS
        } else {
            // What a sandboxed application would say if the rights were wrong.
            log!("connect: {:?}", failed.raw_os_error());
            return None;
        };
        // SAFETY: a valid string.
        let _ = unsafe { WaitNamedPipeW(&name, wait) };
        open().inspect_err(|error| log!("connect: {:?}", error.raw_os_error())).ok()
    }

    fn launch(&self) -> bool {
        if self.launched.get().is_some_and(|at| at.elapsed() < BETWEEN_LAUNCHES) {
            return false;
        }
        self.launched.set(Some(Instant::now()));
        // Not permitted in a Store application (decision 0031).
        start_engine().inspect_err(|error| log!("launch: {}", error.code())).is_ok()
    }
}

/// Whether an engine is listening, busy or not.
pub fn is_running() -> windows::core::Result<bool> {
    let name = pipe_name()?;
    // SAFETY: a valid string.
    Ok(unsafe { WaitNamedPipeW(&name, NMPWAIT_NOWAIT).as_bool() || GetLastError() != ERROR_FILE_NOT_FOUND })
}

fn is(error: &Error, code: u32) -> bool {
    error.raw_os_error() == Some(code as i32)
}

fn pipe_name() -> windows::core::Result<HSTRING> {
    let mut session = 0;
    // SAFETY: writes one number.
    unsafe { ProcessIdToSessionId(std::process::id(), &mut session)? };
    Ok(HSTRING::from(format!(r"\\.\pipe\ohagey_session_{session}")))
}

/// A frame is its length, little-endian, and then the message (decision 0030).
fn transfer(pipe: &mut (impl Read + Write), request: &Request, id: u32) -> Result<Reply> {
    let message = request.encode(id);
    let mut frame = (message.len() as u32).to_le_bytes().to_vec();
    frame.extend(message);
    pipe.write_all(&frame)?;

    let mut length = [0; 4];
    pipe.read_exact(&mut length)?;
    let length = u32::from_le_bytes(length) as usize;
    if length > MAXIMUM_REPLY {
        return Err(ErrorKind::InvalidData.into());
    }
    let mut reply = vec![0; length];
    pipe.read_exact(&mut reply)?;
    decode(&reply, id, request).map_err(|_| ErrorKind::InvalidData.into())
}

/// `CreateProcessW` and not `std`, which would hand the engine every
/// inheritable handle of the application.
fn start_engine() -> windows::core::Result<()> {
    let path = module::beside("OhageyEngine.exe")?;
    // It may write to its command line.
    let mut command: Vec<u16> = format!("\"{}\"\0", path.display()).encode_utf16().collect();
    let startup = STARTUPINFOW { cb: size_of::<STARTUPINFOW>() as u32, ..Default::default() };
    let mut process = PROCESS_INFORMATION::default();
    // SAFETY: valid strings, and the handles are closed.
    unsafe {
        CreateProcessW(
            &HSTRING::from(path.as_path()),
            Some(PWSTR(command.as_mut_ptr())),
            None,
            None,
            false,
            CREATE_NO_WINDOW | DETACHED_PROCESS,
            None,
            PCWSTR::null(),
            &startup,
            &mut process,
        )?;
        let _ = CloseHandle(process.hThread);
        let _ = CloseHandle(process.hProcess);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;

    use super::*;

    /// Answers with what it was given, and remembers what it was asked.
    struct Pipe {
        reply: Cursor<Vec<u8>>,
        asked: Vec<u8>,
    }

    impl Read for Pipe {
        fn read(&mut self, buffer: &mut [u8]) -> Result<usize> {
            // A pipe may give any part of what is there.
            let most = buffer.len().min(3);
            self.reply.read(&mut buffer[..most])
        }
    }

    impl Write for Pipe {
        fn write(&mut self, buffer: &[u8]) -> Result<usize> {
            self.asked.write(buffer)
        }
        fn flush(&mut self) -> Result<()> {
            Ok(())
        }
    }

    fn answering(reply: &[u8]) -> Pipe {
        Pipe { reply: Cursor::new(reply.to_vec()), asked: vec![] }
    }

    #[test]
    fn a_frame_there_and_back() {
        // request_id 7, and an empty commit reply.
        let mut pipe = answering(&[4, 0, 0, 0, 8, 7, 0x22, 0]);
        let request = Request::Commit { reading: "a", text: "b", learn: true };
        assert_eq!(transfer(&mut pipe, &request, 7).expect("a reply"), Reply::Committed);
        assert_eq!(pipe.asked[..4], (pipe.asked.len() as u32 - 4).to_le_bytes());
        assert_eq!(pipe.asked[4..], request.encode(7));
    }

    #[test]
    fn what_cannot_be_trusted_is_an_error() {
        for (what, reply) in [
            ("nothing", &[][..]),
            ("half a length", &[4, 0]),
            ("less than promised", &[4, 0, 0, 0, 8, 7]),
            ("more than anyone sends", &[0, 0, 0, 0x7F]),
            ("the answer to something else", &[4, 0, 0, 0, 8, 6, 0x2A, 0]),
        ] {
            assert!(transfer(&mut answering(reply), &Request::Ping, 7).is_err(), "{what}");
        }
    }
}
