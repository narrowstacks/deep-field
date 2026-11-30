//! The line between `deepfield` and the running wallpaper (the Mac's CLIServer and CLIClient,
//! over a CFMessagePort there). Most commands work on the settings files, which the wallpaper
//! watches; what only the running process knows or can do goes through a named pipe: whether it's
//! paused, its current settings, a change shown with a transition, and quitting.
//!
//! One JSON line each way. The pipe is per user and session, and refuses remote clients.

use std::io::{BufRead, BufReader, Write};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::config::WallpaperConfig;

#[derive(Debug, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "camelCase")]
pub enum Request {
    /// `{"paused": bool, "onDesktop": bool}`
    Status,
    /// The settings showing now (they may be newer than the saved ones by a moment).
    Config,
    /// Shows `config`, moving into it over `fade` seconds (0 cuts), and saves it.
    Apply { config: Box<WallpaperConfig>, fade: f64, style: String },
    Pause { paused: bool },
    Quit,
}

/// The wallpaper's thread message that wakes its loop when a request comes in.
pub const WM_DEEPFIELD_CONTROL: u32 = windows::Win32::UI::WindowsAndMessaging::WM_APP + 3;

fn pipe_name() -> String {
    use windows::Win32::System::RemoteDesktop::ProcessIdToSessionId;
    use windows::Win32::System::Threading::GetCurrentProcessId;
    let mut session = 0u32;
    unsafe {
        let _ = ProcessIdToSessionId(GetCurrentProcessId(), &mut session);
    }
    let user: String = std::env::var("USERNAME").unwrap_or_default().chars().filter(|c| c.is_alphanumeric()).collect();
    format!(r"\\.\pipe\DeepField-{session}-{user}")
}

// MARK: the wallpaper's end

/// Requests in, each with where its reply goes; the wallpaper's loop answers them.
pub struct Server {
    pub requests: Receiver<(Request, Sender<Value>)>,
}

impl Server {
    /// Listens on a thread of its own, posting `WM_DEEPFIELD_CONTROL` to `thread` (the
    /// wallpaper's loop) as each request arrives.
    pub fn start(thread: u32) -> Server {
        let (tx, rx) = channel();
        let _ = std::thread::Builder::new().name("deepfield-control".into()).spawn(move || serve(tx, thread));
        Server { requests: rx }
    }

    pub fn try_next(&self) -> Option<(Request, Sender<Value>)> {
        self.requests.try_recv().ok()
    }
}

fn serve(tx: Sender<(Request, Sender<Value>)>, thread: u32) {
    use std::os::windows::io::FromRawHandle;
    use windows::core::HSTRING;
    use windows::Win32::Foundation::{ERROR_PIPE_CONNECTED, WPARAM, LPARAM};
    use windows::Win32::Storage::FileSystem::PIPE_ACCESS_DUPLEX;
    use windows::Win32::System::Pipes::*;
    use windows::Win32::UI::WindowsAndMessaging::PostThreadMessageW;

    let name = HSTRING::from(pipe_name());
    loop {
        let pipe = unsafe {
            CreateNamedPipeW(&name, PIPE_ACCESS_DUPLEX,
                             PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
                             PIPE_UNLIMITED_INSTANCES, 1 << 16, 1 << 16, 0, None)
        };
        if pipe.is_invalid() {
            eprintln!("deepfield: the command line pipe couldn't be created");
            return;
        }
        let connected = unsafe { ConnectNamedPipe(pipe, None) };
        if let Err(e) = connected {
            if e.code() != ERROR_PIPE_CONNECTED.to_hresult() {
                unsafe {
                    let _ = windows::Win32::Foundation::CloseHandle(pipe);
                }
                continue;
            }
        }
        // the File owns the handle from here and closes it when dropped
        let file = unsafe { std::fs::File::from_raw_handle(pipe.0) };
        let mut reader = BufReader::new(&file);
        let mut line = String::new();
        let reply = match reader.read_line(&mut line).map_err(|e| e.to_string())
            .and_then(|_| serde_json::from_str::<Request>(&line).map_err(|e| format!("bad request: {e}"))) {
            Ok(req) => {
                let (reply_tx, reply_rx) = channel();
                if tx.send((req, reply_tx)).is_err() {
                    return;
                }
                unsafe {
                    let _ = PostThreadMessageW(thread, WM_DEEPFIELD_CONTROL, WPARAM(0), LPARAM(0));
                }
                reply_rx.recv_timeout(Duration::from_secs(30))
                    .unwrap_or_else(|_| serde_json::json!({ "error": "Deep Field is busy; try again" }))
            }
            Err(e) => serde_json::json!({ "error": e }),
        };
        let mut w = &file;
        let _ = writeln!(w, "{reply}");
        let _ = w.flush();
        unsafe {
            let _ = windows::Win32::Storage::FileSystem::FlushFileBuffers(pipe);
            let _ = DisconnectNamedPipe(pipe);
        }
    }
}

pub fn ok() -> Value {
    serde_json::json!({ "ok": true })
}

// MARK: the command's end

/// The wallpaper's reply, or None when it isn't running.
pub fn send(req: &Request) -> Option<Result<Value, String>> {
    let name = pipe_name();
    let mut tries = 0;
    let file = loop {
        match std::fs::OpenOptions::new().read(true).write(true).open(&name) {
            Ok(f) => break f,
            // ERROR_PIPE_BUSY: another command is being answered
            Err(e) if e.raw_os_error() == Some(231) && tries < 50 => {
                tries += 1;
                std::thread::sleep(Duration::from_millis(40));
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return None,
            Err(e) => return Some(Err(format!("Deep Field didn't answer ({e})"))),
        }
    };
    let body = serde_json::to_string(req).ok()?;
    let mut w = &file;
    if let Err(e) = writeln!(w, "{body}") {
        return Some(Err(format!("Deep Field didn't answer ({e})")));
    }
    let mut line = String::new();
    if let Err(e) = BufReader::new(&file).read_line(&mut line) {
        return Some(Err(format!("Deep Field didn't answer ({e})")));
    }
    Some(match serde_json::from_str::<Value>(&line) {
        Ok(v) => match v.get("error").and_then(Value::as_str) {
            Some(e) => Err(e.to_string()),
            None => Ok(v),
        },
        Err(_) => Err("Deep Field gave an answer this command doesn't understand".into()),
    })
}

pub fn is_running() -> bool {
    matches!(send(&Request::Status), Some(Ok(_)))
}

/// The running wallpaper's settings, or None when it isn't running.
pub fn live_config() -> Option<WallpaperConfig> {
    let v = send(&Request::Config)?.ok()?;
    serde_json::from_value(v.get("config")?.clone()).ok()
}
