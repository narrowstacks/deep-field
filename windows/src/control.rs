//! The line between `deepfield` and the running wallpaper (the Mac's CLIServer and CLIClient,
//! over a CFMessagePort there). Most commands work on the settings files, which the wallpaper
//! watches; what only the running process knows or can do goes through a named pipe: whether it's
//! paused, its current settings, a settings change (from the command or the Customize window, so
//! the wallpaper is the only process writing config.json), and quitting.
//!
//! The messages and their framing are `deepfield_desktop::control`'s; this is the pipe. It is per user and
//! session, open to its owner only, refuses remote clients, and can't be taken first by another
//! process, since the wallpaper makes the first instance with FILE_FLAG_FIRST_PIPE_INSTANCE.

use std::fs::File;
use std::os::windows::io::{AsRawHandle, FromRawHandle};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use serde_json::Value;
use windows::core::HSTRING;
use windows::Win32::Foundation::HANDLE;

pub use deepfield_desktop::control::{ok, Reply, Request};
use deepfield_desktop::control::{self as wire, Inbox, Outbox, Transport};
use deepfield_desktop::supervise::{Panicked, Supervisor};
use crate::config::WallpaperConfig;

/// The wallpaper's thread message that wakes its loop when a request comes in.
pub const WM_DEEPFIELD_CONTROL: u32 = windows::Win32::UI::WindowsAndMessaging::WM_APP + 3;

/// How long a client may take to send its request, or to read its reply.
const IO_LIMIT: Duration = Duration::from_secs(5);
/// How long a client waits for the wallpaper's loop before it hears "busy".
const REPLY_WAIT: Duration = Duration::from_secs(30);
/// The same for a settings change, which the Customize window sends from its UI thread: a loop
/// held up (rebuilding the renderer, say) mustn't freeze the window. A change answered "busy" is
/// never applied later (`Outbox::deliver`), so the sender keeps it pending and sends it again.
pub const PATCH_WAIT: Duration = Duration::from_millis(1500);
/// Clients whose requests go to the loop at once. Each one past this still gets a thread of its
/// own, but only to read its request and answer "busy", within IO_LIMIT.
const MAX_CLIENTS: usize = 16;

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
    inbox: Inbox,
    /// The pipe is made and taking clients (set from the retry thread once it is).
    up: Arc<AtomicBool>,
    /// What `pipe_change` last reported.
    reported: std::cell::Cell<Option<bool>>,
}

impl Server {
    /// Listens on a thread of its own, posting `WM_DEEPFIELD_CONTROL` to `thread` (the
    /// wallpaper's loop) as each request arrives. The pipe exists once this returns, so a command
    /// sent while the wallpaper is still starting waits for its answer instead of finding nothing.
    ///
    /// When the name is still taken, it tries again every few seconds in the background: a copy
    /// that stopped may still be ending (its message box comes from a helper, so it doesn't wait
    /// on that), or another process may hold the name.
    pub fn start(thread: u32) -> Server {
        let (outbox, inbox) = wire::queue();
        let name = pipe_name();
        let up = Arc::new(AtomicBool::new(false));
        // until it's made, commands find the pipe missing, as if the wallpaper weren't running
        match listen_with(name.clone(), thread, outbox.clone()) {
            Ok(()) => up.store(true, Ordering::SeqCst),
            Err(e) => {
                log_error!("the command line pipe couldn't be created ({e}); trying again every {LISTEN_RETRY:?}");
                let made = up.clone();
                let retry = std::thread::Builder::new().name("deepfield-control-retry".into()).spawn(move || loop {
                    std::thread::sleep(LISTEN_RETRY);
                    match listen_with(name.clone(), thread, outbox.clone()) {
                        Ok(()) => {
                            log_info!("the command line pipe is up");
                            made.store(true, Ordering::SeqCst);
                            return;
                        }
                        Err(e) => log_debug!("the command line pipe still couldn't be created: {e}"),
                    }
                });
                if let Err(e) = retry {
                    log_error!("the command line pipe won't be tried again: {e}");
                }
            }
        }
        Server { inbox, up, reported: Default::default() }
    }

    /// Listens on the pipe `name`; an error when it can't be made, or another process has it.
    pub fn listen(name: String, thread: u32) -> Result<Server, String> {
        let (outbox, inbox) = wire::queue();
        listen_with(name, thread, outbox)?;
        Ok(Server { inbox, up: Arc::new(AtomicBool::new(true)), reported: Default::default() })
    }

    /// Whether the pipe is up, the first time it's asked and then each time that changes, for
    /// the tray's note (`Problem::Pipe`); None when nothing changed.
    pub fn pipe_change(&self) -> Option<bool> {
        let up = self.up.load(Ordering::SeqCst);
        (self.reported.replace(Some(up)) != Some(up)).then_some(up)
    }

    pub fn try_next(&self) -> Option<(Request, Reply)> {
        self.inbox.try_next()
    }
}

/// How often `Server::start` tries for the pipe again while another process has its name.
const LISTEN_RETRY: Duration = Duration::from_secs(5);

/// Makes the pipe's first instance and starts accepting clients on it, their requests going to
/// `outbox`.
fn listen_with(name: String, thread: u32, outbox: Outbox) -> Result<(), String> {
    // made once, since `Server::start` may try again and again
    static SD: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
    let name = HSTRING::from(name);
    let sd = *SD.get_or_init(owner_only);
    let first = create(&name, sd, true).map_err(|e| e.to_string())?;
    let pipe = first.0 as usize;
    std::thread::Builder::new()
        .name("deepfield-control".into())
        .spawn(move || accept(name, sd, HANDLE(pipe as _), outbox, thread))
        .map_err(|e| {
            unsafe {
                let _ = windows::Win32::Foundation::CloseHandle(first);
            }
            e.to_string()
        })?;
    Ok(())
}

/// The user a process runs as, as a SID string; None when its token can't be read (another
/// user's process, for one).
unsafe fn user_sid(process: HANDLE) -> Option<String> {
    use windows::core::PWSTR;
    use windows::Win32::Foundation::{CloseHandle, LocalFree, HLOCAL};
    use windows::Win32::Security::Authorization::ConvertSidToStringSidW;
    use windows::Win32::Security::{GetTokenInformation, TokenUser, TOKEN_QUERY, TOKEN_USER};
    use windows::Win32::System::Threading::OpenProcessToken;
    let mut token = HANDLE::default();
    OpenProcessToken(process, TOKEN_QUERY, &mut token).ok()?;
    let mut len = 0u32;
    let _ = GetTokenInformation(token, TokenUser, None, 0, &mut len);
    // u64s, so the TOKEN_USER read from the start is aligned
    let mut buf = vec![0u64; (len as usize).div_ceil(8)];
    let got = GetTokenInformation(token, TokenUser, Some(buf.as_mut_ptr().cast()), len, &mut len);
    let _ = CloseHandle(token);
    got.ok()?;
    let user = &*(buf.as_ptr() as *const TOKEN_USER);
    let mut text = PWSTR::null();
    ConvertSidToStringSidW(user.User.Sid, &mut text).ok()?;
    let sid = text.to_string().ok();
    let _ = LocalFree(HLOCAL(text.0.cast()));
    sid
}

/// Whether the process at the other end of a client's `pipe` runs as this user. The pipe's name
/// can be guessed, so another account's process that made it first would otherwise be sent the
/// commands and settings changes meant for this user's wallpaper. An error says why it couldn't
/// be told (another user's process usually can't be looked into, so that is the likely cause).
fn server_is_ours(pipe: HANDLE) -> Result<bool, String> {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Pipes::GetNamedPipeServerProcessId;
    use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION};
    unsafe {
        let mut pid = 0u32;
        GetNamedPipeServerProcessId(pipe, &mut pid).map_err(|e| format!("no server process: {e}"))?;
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid)
            .map_err(|e| format!("process {pid} can't be opened: {e}"))?;
        let theirs = user_sid(process);
        let _ = CloseHandle(process);
        let theirs = theirs.ok_or(format!("process {pid}'s user can't be read"))?;
        let ours = user_sid(GetCurrentProcess()).ok_or("this process's user can't be read")?;
        Ok(theirs == ours)
    }
}

/// A security descriptor (as an address, so it can cross threads) whose DACL lets only this user
/// in, or 0 for the default one when it can't be made. Kept for the life of the process: every
/// pipe instance is made with it.
fn owner_only() -> usize {
    use windows::Win32::Security::Authorization::{ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1};
    use windows::Win32::Security::PSECURITY_DESCRIPTOR;
    use windows::Win32::System::Threading::GetCurrentProcess;
    unsafe {
        let Some(sid) = user_sid(GetCurrentProcess()) else {
            log_warn!("the command line pipe keeps Windows' default access: this user's SID couldn't be read");
            return 0;
        };
        // a protected DACL with one entry: full access for this user, nobody else
        let sddl = HSTRING::from(format!("D:P(A;;GA;;;{sid})"));
        let mut sd = PSECURITY_DESCRIPTOR::default();
        match ConvertStringSecurityDescriptorToSecurityDescriptorW(&sddl, SDDL_REVISION_1, &mut sd, None) {
            Ok(()) => sd.0 as usize,
            Err(e) => {
                log_warn!("the command line pipe keeps Windows' default access: {e}");
                0
            }
        }
    }
}

/// One instance of the pipe. The first one claims the name, so a process that made it earlier
/// (another user's, say) makes this fail rather than sit in front of the wallpaper.
fn create(name: &HSTRING, sd: usize, first: bool) -> windows::core::Result<HANDLE> {
    use windows::Win32::Security::SECURITY_ATTRIBUTES;
    use windows::Win32::Storage::FileSystem::{FILE_FLAG_FIRST_PIPE_INSTANCE, PIPE_ACCESS_DUPLEX};
    use windows::Win32::System::Pipes::*;
    let attrs = (sd != 0).then(|| SECURITY_ATTRIBUTES {
        nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32,
        lpSecurityDescriptor: sd as *mut _,
        bInheritHandle: false.into(),
    });
    let open = if first { PIPE_ACCESS_DUPLEX | FILE_FLAG_FIRST_PIPE_INSTANCE } else { PIPE_ACCESS_DUPLEX };
    let pipe = unsafe {
        CreateNamedPipeW(name, open, PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
                         PIPE_UNLIMITED_INSTANCES, 1 << 16, 1 << 16, 0, attrs.as_ref().map(|a| a as *const _))
    };
    if pipe.is_invalid() {
        return Err(windows::core::Error::from_win32());
    }
    Ok(pipe)
}

/// The pipe's worker, as the log and the tray name it when it stops after a bug.
const FEATURE: &str = "the connection to commands and Customize";

/// Takes clients on `pipe` (`take_clients`), carrying on after a panic with the instance it was
/// waiting on, and closing it after `supervise::PANICS` close together: then commands find the
/// wallpaper missing, and the tray says a bug stopped this.
fn accept(name: HSTRING, sd: usize, mut pipe: HANDLE, outbox: Outbox, thread: u32) {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Pipes::DisconnectNamedPipe;
    let clients = Arc::new(AtomicUsize::new(0));
    let mut guard = Supervisor::new(FEATURE);
    loop {
        match guard.run(|| take_clients(&name, sd, &mut pipe, &outbox, thread, &clients)) {
            Ok(never) => match never {},
            // whatever the panic left it in, the instance waits for a new client
            Err(Panicked::Again) => unsafe {
                let _ = DisconnectNamedPipe(pipe);
            },
            Err(Panicked::Stop) => {
                unsafe {
                    let _ = CloseHandle(pipe);
                }
                return;
            }
        }
    }
}

/// Waits for each client on `pipe`, then makes the next instance before handing this one to a
/// thread of its own. An instance is always there to connect to, so a command never finds the
/// pipe missing between two others, and a client that stalls holds up only itself. `pipe` is
/// always the instance not yet handed on, so `accept` can wait on it again after a panic.
fn take_clients(name: &HSTRING, sd: usize, pipe: &mut HANDLE, outbox: &Outbox, thread: u32,
                clients: &Arc<AtomicUsize>) -> std::convert::Infallible {
    use windows::Win32::Foundation::{ERROR_NO_DATA, ERROR_PIPE_CONNECTED};
    use windows::Win32::System::Pipes::{ConnectNamedPipe, DisconnectNamedPipe};
    loop {
        if let Err(e) = unsafe { ConnectNamedPipe(*pipe, None) } {
            if e.code() != ERROR_PIPE_CONNECTED.to_hresult() {
                // The instance is used again, not closed, so there's no moment without one.
                // ERROR_NO_DATA is a client that came and went first; anything else is logged
                // and waited out, so a lasting failure can't spin.
                let pause = if e.code() == ERROR_NO_DATA.to_hresult() {
                    Duration::from_millis(10)
                } else {
                    log_error!("the command line pipe couldn't wait for a client: {e}");
                    Duration::from_secs(1)
                };
                unsafe {
                    let _ = DisconnectNamedPipe(*pipe);
                }
                std::thread::sleep(pause);
                continue;
            }
        }
        let next = loop {
            match create(name, sd, false) {
                Ok(p) => break p,
                Err(e) => {
                    log_error!("the command line pipe couldn't take another client: {e}");
                    std::thread::sleep(Duration::from_secs(1));
                }
            }
        };
        let connected = std::mem::replace(pipe, next);
        // the File owns the handle from here and closes it when dropped
        let file = unsafe { File::from_raw_handle(connected.0) };
        let crowded = clients.fetch_add(1, Ordering::SeqCst) >= MAX_CLIENTS;
        // gives the count back however the client's thread ends, or if it never starts
        let slot = Slot(clients.clone());
        let outbox = outbox.clone();
        let spawned = std::thread::Builder::new().name("deepfield-control-client".into()).spawn(move || {
            let _slot = slot;
            serve(file, &outbox, thread, crowded);
        });
        if let Err(e) = spawned {
            log_error!("the command line pipe couldn't answer a client: {e}");
        }
    }
}

/// One client in `accept`'s count of clients being answered.
struct Slot(Arc<AtomicUsize>);

impl Drop for Slot {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

/// One client: its request, the loop's answer, and the reply read, each within its time.
fn serve(file: File, outbox: &Outbox, thread: u32, crowded: bool) {
    use windows::Win32::Foundation::{LPARAM, WPARAM};
    use windows::Win32::Storage::FileSystem::FlushFileBuffers;
    use windows::Win32::System::Pipes::DisconnectNamedPipe;
    use windows::Win32::UI::WindowsAndMessaging::PostThreadMessageW;
    let watchdog = Watchdog::start();
    watchdog.limit(IO_LIMIT);
    let _ = wire::answer(&mut &file, |req| {
        if crowded {
            return serde_json::json!({ "error": "Deep Field is busy; try again" });
        }
        // the loop's own wait is bounded by REPLY_WAIT, and no pipe I/O happens meanwhile
        watchdog.pause();
        let wait = if matches!(req, Request::Patch { .. }) { PATCH_WAIT } else { REPLY_WAIT };
        let reply = outbox.deliver(req, wait, || unsafe {
            let _ = PostThreadMessageW(thread, WM_DEEPFIELD_CONTROL, WPARAM(0), LPARAM(0));
        });
        watchdog.limit(IO_LIMIT);
        reply
    });
    let pipe = HANDLE(file.as_raw_handle());
    unsafe {
        // until the client has read the reply, since disconnecting throws away what's unread
        let _ = FlushFileBuffers(pipe);
        let _ = DisconnectNamedPipe(pipe);
    }
    drop(watchdog);
}

enum Watch {
    Off,
    Until(Instant),
    Done,
}

/// Cancels the pipe I/O of the thread that started it once a deadline passes: synchronous pipe
/// reads and writes have no timeout of their own.
struct Watchdog {
    state: Arc<(Mutex<Watch>, Condvar)>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl Watchdog {
    fn start() -> Watchdog {
        use windows::Win32::Foundation::CloseHandle;
        use windows::Win32::System::IO::CancelSynchronousIo;
        use windows::Win32::System::Threading::{GetCurrentThreadId, OpenThread, THREAD_TERMINATE};
        let state = Arc::new((Mutex::new(Watch::Off), Condvar::new()));
        // CancelSynchronousIo needs a real handle with terminate access, not the pseudo handle
        let me = match unsafe { OpenThread(THREAD_TERMINATE, false, GetCurrentThreadId()) } {
            Ok(h) => Some(h.0 as usize),
            Err(e) => {
                log_warn!("a command line client is answered without a time limit: {e}");
                None
            }
        };
        let shared = state.clone();
        let thread = me.and_then(|me| {
            let spawned = std::thread::Builder::new().name("deepfield-control-watchdog".into()).spawn(move || {
                let (lock, cv) = &*shared;
                let mut s = lock.lock().unwrap_or_else(|e| e.into_inner());
                loop {
                    match *s {
                        Watch::Done => break,
                        // Again each round while it is late: a cancel that lands just before the
                        // I/O starts misses it.
                        Watch::Until(t) if Instant::now() >= t => unsafe {
                            let _ = CancelSynchronousIo(HANDLE(me as _));
                        },
                        _ => {}
                    }
                    s = cv.wait_timeout(s, Duration::from_millis(100)).unwrap_or_else(|e| e.into_inner()).0;
                }
                unsafe {
                    let _ = CloseHandle(HANDLE(me as _));
                }
            });
            match spawned {
                Ok(t) => Some(t),
                Err(e) => {
                    log_warn!("a command line client is answered without a time limit: {e}");
                    unsafe {
                        let _ = CloseHandle(HANDLE(me as _));
                    }
                    None
                }
            }
        });
        Watchdog { state, thread }
    }

    fn set(&self, w: Watch) {
        let (lock, cv) = &*self.state;
        *lock.lock().unwrap_or_else(|e| e.into_inner()) = w;
        cv.notify_one();
    }

    fn limit(&self, d: Duration) {
        self.set(Watch::Until(Instant::now() + d));
    }

    fn pause(&self) {
        self.set(Watch::Off);
    }
}

impl Drop for Watchdog {
    fn drop(&mut self) {
        self.set(Watch::Done);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

// MARK: the command's end

/// The running wallpaper's pipe, as the command reaches it.
pub struct Pipe(String);

impl Pipe {
    pub fn this_session() -> Pipe {
        Pipe(pipe_name())
    }
}

impl Transport for Pipe {
    type Stream = File;

    fn connect(&self) -> std::io::Result<Option<File>> {
        const ERROR_PIPE_BUSY: i32 = 231;
        let deadline = Instant::now() + IO_LIMIT;
        loop {
            match std::fs::OpenOptions::new().read(true).write(true).open(&self.0) {
                Ok(f) => {
                    let why = match server_is_ours(HANDLE(f.as_raw_handle())) {
                        Ok(true) => return Ok(Some(f)),
                        Ok(false) => "Deep Field's pipe belongs to another user's process".to_string(),
                        Err(e) => format!("couldn't check who owns Deep Field's pipe ({e})"),
                    };
                    log_error!("{why}; nothing was sent");
                    return Err(std::io::Error::new(std::io::ErrorKind::PermissionDenied, why));
                }
                // every instance is taken for a moment (the next one is on its way)
                Err(e) if e.raw_os_error() == Some(ERROR_PIPE_BUSY) && Instant::now() < deadline => {
                    std::thread::sleep(Duration::from_millis(20));
                }
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
                Err(e) => return Err(e),
            }
        }
    }
}

/// The wallpaper's reply, or None when it isn't running.
pub fn send(req: &Request) -> Option<Result<Value, String>> {
    wire::send(&Pipe::this_session(), req)
}

/// How long the Customize window waits for a settings change to be answered: PATCH_WAIT for the
/// loop, with room for connecting and the I/O. Past it the change stays pending and is sent
/// again, so a wallpaper that is stopped whole can't keep the window's saves waiting for good.
pub const PATCH_DEADLINE: Duration = Duration::from_secs(3);

/// Sends `req` from a thread of its own, to be answered within `limit`.
pub fn send_in_background(req: Request, limit: Duration) -> wire::Sending {
    wire::Sending::start(Pipe::this_session(), req, limit)
}

/// Whether the wallpaper answers. `launch` asks the mutex instead, which is there from its first
/// moment.
pub fn is_running() -> bool {
    matches!(send(&Request::Status), Some(Ok(_)))
}

/// The running wallpaper's settings, or None when it isn't running.
pub fn live_config() -> Option<WallpaperConfig> {
    let v = send(&Request::Config)?.ok()?;
    serde_json::from_value(v.get("config")?.clone()).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader, Write};

    /// A pipe of the test's own, with a loop answering Status the way the wallpaper's does.
    fn serve(tag: &str) -> (String, Pipe) {
        let name = format!(r"\\.\pipe\DeepField-test-{tag}-{}", std::process::id());
        let server = Server::listen(name.clone(), 0).unwrap();
        std::thread::spawn(move || loop {
            while let Some((req, reply)) = server.try_next() {
                reply.send(match req {
                    Request::Status => serde_json::json!({ "paused": false, "onDesktop": true }),
                    _ => ok(),
                });
            }
            std::thread::sleep(Duration::from_millis(1));
        });
        (name.clone(), Pipe(name))
    }

    #[test]
    fn every_command_gets_through() {
        let (_, pipe) = serve("many");
        for i in 0..200 {
            let r = wire::send(&pipe, &Request::Status);
            assert!(matches!(r, Some(Ok(_))), "#{i}: {r:?}");
        }
        let pipe = Arc::new(pipe);
        let threads: Vec<_> = (0..8).map(|_| {
            let pipe = pipe.clone();
            std::thread::spawn(move || {
                (0..25).map(|_| wire::send(&*pipe, &Request::Status)).filter(|r| !matches!(r, Some(Ok(_)))).count()
            })
        }).collect();
        assert_eq!(threads.into_iter().map(|h| h.join().unwrap()).sum::<usize>(), 0);
    }

    #[test]
    fn a_pipe_made_by_this_user_passes_the_owner_check() {
        let (_, pipe) = serve("owner");
        let f = pipe.connect().unwrap().unwrap();
        assert_eq!(server_is_ours(HANDLE(f.as_raw_handle())), Ok(true));
    }

    #[test]
    fn the_pipe_state_is_reported_once_per_change() {
        let name = format!(r"\\.\pipe\DeepField-test-state-{}", std::process::id());
        let server = Server::listen(name, 0).unwrap();
        assert_eq!(server.pipe_change(), Some(true));
        assert_eq!(server.pipe_change(), None);
        server.up.store(false, Ordering::SeqCst);
        assert_eq!(server.pipe_change(), Some(false));
        assert_eq!(server.pipe_change(), None);
    }

    #[test]
    fn the_name_cant_be_taken_twice() {
        let (name, _pipe) = serve("first");
        assert!(Server::listen(name, 0).is_err());
    }

    #[test]
    fn an_oversized_request_is_refused() {
        let (_, pipe) = serve("big");
        let mut f = pipe.connect().unwrap().unwrap();
        let line = format!("{{\"op\":\"status\",\"x\":\"{}\"}}\n", "x".repeat(2 << 20));
        // the server stops reading at 1 MB, so the write fails, or it ends and the reply refuses
        let wrote = f.write_all(line.as_bytes());
        let mut reply = String::new();
        let read = BufReader::new(&f).read_line(&mut reply);
        assert!(wrote.is_err() || read.is_err() || wire::parse_reply(&reply).unwrap_err().contains("longer than"),
                "{reply}");
        assert!(matches!(wire::send(&pipe, &Request::Status), Some(Ok(_))));
    }

    #[test]
    fn a_stalled_client_holds_up_nobody_and_is_let_go() {
        let (_, pipe) = serve("stall");
        let stalled = pipe.connect().unwrap().unwrap();
        let start = Instant::now();
        assert!(matches!(wire::send(&pipe, &Request::Status), Some(Ok(_))));
        assert!(start.elapsed() < Duration::from_secs(2), "{:?}", start.elapsed());
        // after IO_LIMIT the server gives up on it and the connection ends
        let mut line = String::new();
        let read = BufReader::new(&stalled).read_line(&mut line);
        assert!(read.is_err() || line.is_empty() || line.contains("error"), "{line}");
        assert!(start.elapsed() < IO_LIMIT * 3);
    }

    #[test]
    fn a_missing_pipe_is_not_running() {
        let pipe = Pipe(format!(r"\\.\pipe\DeepField-test-none-{}", std::process::id()));
        assert!(wire::send(&pipe, &Request::Status).is_none());
    }
}
