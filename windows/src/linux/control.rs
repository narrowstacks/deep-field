//! The line between `deepfield` (and the Customize window) and the running wallpaper, as on
//! Windows but over a Unix socket in the user's runtime folder (`super::runtime_dir`, open to its
//! owner only). The messages and their framing are `deepfield_desktop::control`'s.

use std::cell::Cell;
use std::io;
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Duration;

use serde_json::Value;

pub use deepfield_desktop::control::{ok, Reply, Request};
use deepfield_desktop::control::{self as wire, Inbox, Outbox, Transport};

use super::Waker;

/// How long a client may take to send its request, or to read its reply.
const IO_LIMIT: Duration = Duration::from_secs(5);
/// How long a client waits for the wallpaper's loop before it hears "busy".
const REPLY_WAIT: Duration = Duration::from_secs(30);
/// The same for a settings change, which the Customize window sends from its UI thread (see
/// Windows' `control::PATCH_WAIT`).
pub const PATCH_WAIT: Duration = Duration::from_millis(1500);
/// How long the Customize window waits for a settings change to be answered: PATCH_WAIT, with
/// room for connecting and the I/O.
pub const PATCH_DEADLINE: Duration = Duration::from_secs(3);
/// Clients whose requests go to the loop at once; the rest hear "busy".
const MAX_CLIENTS: usize = 16;

pub fn socket_path() -> PathBuf {
    super::runtime_dir().join("control.sock")
}

// MARK: the wallpaper's end

/// Requests in, each with where its reply goes; the wallpaper's loop answers them.
pub struct Server {
    inbox: Inbox,
    up: bool,
    /// What `pipe_change` last reported.
    reported: Cell<Option<bool>>,
}

impl Server {
    /// Listens on a thread of its own, waking the loop as each request arrives. Only the process
    /// holding the wallpaper's lock calls this, so a socket file already there was left by a copy
    /// that ended without removing it, and is replaced.
    pub fn start(wake: Waker) -> Server {
        let (outbox, inbox) = wire::queue();
        let up = match listen(outbox, wake) {
            Ok(()) => true,
            Err(e) => {
                log_error!("the command line socket couldn't be made: {e}");
                false
            }
        };
        Server { inbox, up, reported: Cell::new(None) }
    }

    /// Whether the socket is up, the first time it's asked and then each time that changes, for
    /// the tray's note (`Problem::Pipe`).
    pub fn pipe_change(&self) -> Option<bool> {
        (self.reported.replace(Some(self.up)) != Some(self.up)).then_some(self.up)
    }

    pub fn try_next(&self) -> Option<(Request, Reply)> {
        self.inbox.try_next()
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        if self.up {
            let _ = std::fs::remove_file(socket_path());
        }
    }
}

fn listen(outbox: Outbox, wake: Waker) -> io::Result<()> {
    let path = socket_path();
    let _ = std::fs::remove_file(&path);
    let listener = UnixListener::bind(&path)?;
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600))?;
    let clients = Arc::new(AtomicUsize::new(0));
    std::thread::Builder::new().name("deepfield-control".into()).spawn(move || {
        for stream in listener.incoming() {
            let stream = match stream {
                Ok(s) => s,
                Err(e) => {
                    log_warn!("the command line socket couldn't take a client: {e}");
                    std::thread::sleep(Duration::from_millis(100));
                    continue;
                }
            };
            let crowded = clients.fetch_add(1, Ordering::SeqCst) >= MAX_CLIENTS;
            let slot = Slot(clients.clone());
            let (outbox, wake) = (outbox.clone(), wake.clone());
            let spawned = std::thread::Builder::new().name("deepfield-control-client".into()).spawn(move || {
                let _slot = slot;
                serve(stream, &outbox, &wake, crowded);
            });
            if let Err(e) = spawned {
                log_error!("the command line socket couldn't answer a client: {e}");
            }
        }
    })?;
    Ok(())
}

/// One client in the count of clients being answered.
struct Slot(Arc<AtomicUsize>);

impl Drop for Slot {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

/// One client: its request, the loop's answer, and the reply written, each within its time.
fn serve(mut stream: UnixStream, outbox: &Outbox, wake: &Waker, crowded: bool) {
    let _ = stream.set_read_timeout(Some(IO_LIMIT));
    let _ = stream.set_write_timeout(Some(IO_LIMIT));
    let _ = wire::answer(&mut stream, |req| {
        if crowded {
            return serde_json::json!({ "error": "Deep Field is busy; try again" });
        }
        let wait = if matches!(req, Request::Patch { .. }) { PATCH_WAIT } else { REPLY_WAIT };
        outbox.deliver(req, wait, || wake.wake())
    });
}

// MARK: the command's end

/// The wallpaper's socket, for `deepfield_desktop::control::send`.
pub struct Socket;

impl Transport for Socket {
    type Stream = UnixStream;

    fn connect(&self) -> io::Result<Option<UnixStream>> {
        match UnixStream::connect(socket_path()) {
            Ok(s) => {
                s.set_read_timeout(Some(REPLY_WAIT + IO_LIMIT))?;
                s.set_write_timeout(Some(IO_LIMIT))?;
                Ok(Some(s))
            }
            // no socket, or one a copy that ended left behind
            Err(e) if matches!(e.kind(), io::ErrorKind::NotFound | io::ErrorKind::ConnectionRefused) => Ok(None),
            Err(e) => Err(e),
        }
    }
}

/// The wallpaper's reply, or None when it isn't running.
pub fn send(req: &Request) -> Option<Result<Value, String>> {
    wire::send(&Socket, req)
}

/// Sends `req` from a thread of its own, to be answered within `limit`.
pub fn send_in_background(req: Request, limit: Duration) -> wire::Sending {
    wire::Sending::start(Socket, req, limit)
}
