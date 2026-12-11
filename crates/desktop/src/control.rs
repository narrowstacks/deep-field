//! The command line's line to the running wallpaper, apart from how it travels: the requests, one
//! JSON line each way, and the queue that hands each request to the wallpaper's loop. Each host
//! supplies the connection as a `Transport` and listens on it: Windows' named pipe
//! (`crates/windows/src/control.rs`), and a Unix socket can do the same.

use std::io::{self, BufRead, BufReader, Read, Write};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender, TryRecvError};
use std::sync::Arc;
use std::time::{Duration, Instant};

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use deepfield_core::config::WallpaperConfig;
use deepfield_core::keys::{apply_patch, patch_between, Patch};

/// The longest line either side reads. A settings payload is tens of kilobytes; the limit keeps a
/// client that never ends its line from growing the wallpaper's memory without end.
pub const MAX_LINE: usize = 1 << 20;

#[derive(Debug, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "camelCase")]
pub enum Request {
    /// `{"paused": bool, "onDesktop": bool}`
    Status,
    /// The settings showing now (they may be newer than the saved ones by a moment).
    Config,
    /// Applies the changed settings in `patch` (`keys::patch_between`) to the settings showing
    /// now, moves into the result over `fade` seconds (0 cuts) with the transition `style`, and
    /// saves it. While the wallpaper runs every other writer sends its changes this way, so it is
    /// the only process writing config.json and no change is written over by an older copy. The
    /// reply is `{"config": ..., "warnings": [...]}`: the settings now, and `deepfield set`'s
    /// notes on values that were clamped.
    Patch { patch: Patch, fade: f64, style: String },
    Pause { paused: bool },
    Quit,
}

pub fn ok() -> Value {
    serde_json::json!({ "ok": true })
}

/// The answer a client gets when the loop can't take its request now. The Customize window keeps
/// a change answered this way pending and sends it again.
pub fn busy() -> Value {
    serde_json::json!({ "error": "Deep Field is busy; try again" })
}

// MARK: framing

/// One line, newline included, of at most `MAX_LINE` bytes. A longer one is an error rather than
/// a buffer that keeps growing.
fn read_line(reader: &mut impl BufRead) -> io::Result<String> {
    let mut line = String::new();
    reader.take(MAX_LINE as u64 + 1).read_line(&mut line)?;
    if line.len() > MAX_LINE {
        return Err(io::Error::new(io::ErrorKind::InvalidData, format!("the message is longer than {} MB", MAX_LINE >> 20)));
    }
    Ok(line)
}

/// The first line of `reader` as a request. The error is the text of the reply the client gets:
/// the read failed (including bytes that aren't UTF-8 and a line over `MAX_LINE`), or the line
/// isn't a request. One connection carries one request, so anything after the first line is left
/// unread.
pub fn read_request<T: DeserializeOwned>(reader: &mut impl BufRead) -> Result<T, String> {
    let line = read_line(reader).map_err(|e| e.to_string())?;
    serde_json::from_str::<T>(&line).map_err(|e| format!("bad request: {e}"))
}

/// A reply line as the command sees it: the reply itself, or the message of an `error` reply.
pub fn parse_reply(line: &str) -> Result<Value, String> {
    match serde_json::from_str::<Value>(line) {
        Ok(v) => match v.get("error").and_then(Value::as_str) {
            Some(e) => Err(e.to_string()),
            None => Ok(v),
        },
        Err(_) => Err("Deep Field gave an answer this command doesn't understand".into()),
    }
}

/// `body` and its newline in one write, so a reader never sees half a message and a pause.
fn write_line(w: &mut impl Write, body: &str) -> io::Result<()> {
    let mut line = String::with_capacity(body.len() + 1);
    line.push_str(body);
    line.push('\n');
    w.write_all(line.as_bytes())?;
    w.flush()
}

// MARK: the command's end

/// How the command reaches the running wallpaper: a named pipe on Windows, a Unix socket elsewhere.
pub trait Transport {
    type Stream: Read + Write;
    /// A connection to the wallpaper, or None when nothing is listening.
    fn connect(&self) -> io::Result<Option<Self::Stream>>;
}

/// The wallpaper's reply, or None when it isn't running.
pub fn send<T: Transport>(transport: &T, req: &Request) -> Option<Result<Value, String>> {
    let didnt = |e: io::Error| format!("Deep Field didn't answer ({e})");
    let mut stream = match transport.connect() {
        Ok(Some(s)) => s,
        Ok(None) => return None,
        Err(e) => return Some(Err(didnt(e))),
    };
    let body = match serde_json::to_string(req) {
        Ok(b) => b,
        Err(e) => return Some(Err(format!("couldn't write the request ({e})"))),
    };
    if let Err(e) = write_line(&mut stream, &body) {
        return Some(Err(didnt(e)));
    }
    Some(read_line(&mut BufReader::new(&mut stream)).map_err(didnt).and_then(|line| parse_reply(&line)))
}

/// What `send` gave: the reply, an error, or None when the wallpaper isn't running.
pub type Sent = Option<Result<Value, String>>;

/// How long the Customize window waits for a settings change to be answered: the wallpaper's
/// loop answers within 1.5 s (each host's `PATCH_WAIT`), with room for connecting and the I/O.
/// Past it the change stays pending and is sent again, so a wallpaper that is stopped whole can't
/// keep the window's saves waiting for good.
pub const PATCH_DEADLINE: Duration = Duration::from_secs(3);

/// A request sent from a thread of its own, so a window sending it isn't held up, with a deadline
/// of the client's own. The wallpaper answers "busy" in time when its loop is held up, but a
/// process stopped whole would otherwise keep the sender waiting for good. Once the deadline
/// passes the thread is left to finish by itself; a change it still delivers is applied, which
/// does no harm, since the sender keeps it pending and sends the same values again.
pub struct Sending {
    reply: Receiver<Sent>,
    deadline: Instant,
    limit: Duration,
}

impl Sending {
    /// Sends `request` over `transport` on a new thread, to be answered within `limit`.
    pub fn start<T: Transport + Send + 'static>(transport: T, request: Request, limit: Duration) -> Sending {
        let (tx, rx) = channel();
        let sender = tx.clone();
        let spawned = std::thread::Builder::new().name("deepfield-send".into()).spawn(move || {
            // the sender may have stopped waiting
            let _ = sender.send(send(&transport, &request));
        });
        if let Err(e) = spawned {
            let _ = tx.send(Some(Err(format!("couldn't send the request ({e})"))));
        }
        Sending { reply: rx, deadline: Instant::now() + limit, limit }
    }

    /// One that already has its answer, for a host with nothing to send to.
    pub fn answered(sent: Sent) -> Sending {
        let (tx, rx) = channel();
        let _ = tx.send(sent);
        Sending { reply: rx, deadline: Instant::now(), limit: Duration::ZERO }
    }

    /// The answer once there is one, or an error once the deadline has passed; None meanwhile.
    pub fn try_answer(&self) -> Option<Sent> {
        match self.reply.try_recv() {
            Ok(sent) => Some(sent),
            Err(TryRecvError::Disconnected) => Some(stopped()),
            Err(TryRecvError::Empty) => (Instant::now() >= self.deadline).then(|| self.late()),
        }
    }

    /// Waits for the answer, up to the deadline.
    pub fn wait(self) -> Sent {
        let deadline = self.deadline;
        self.wait_until(deadline)
    }

    /// Waits for the answer, up to the deadline or `cap`, whichever comes first: an error at
    /// either. A cap already past (or a deadline already passed) doesn't wait at all.
    pub fn wait_until(self, cap: Instant) -> Sent {
        match self.reply.recv_timeout(self.deadline.min(cap).saturating_duration_since(Instant::now())) {
            Ok(sent) => sent,
            Err(RecvTimeoutError::Timeout) => self.late(),
            Err(RecvTimeoutError::Disconnected) => stopped(),
        }
    }

    fn late(&self) -> Sent {
        if Instant::now() < self.deadline {
            // stopped waiting early, at a cap
            return Some(Err("Deep Field didn't answer in time".into()));
        }
        let n = self.limit.as_secs_f64().ceil().max(1.0) as u64;
        Some(Err(format!("Deep Field didn't answer within {n} second{}", if n == 1 { "" } else { "s" })))
    }
}

/// The sending thread ended without an answer (it panicked).
fn stopped() -> Sent {
    Some(Err("the request stopped before Deep Field answered".into()))
}

/// After a settings change was answered: the settings the wallpaper saved (`answer`) with the
/// edits made since the change left (`sent` to `now`) on top, and whether there are any, which
/// are still to be sent. An error when those edits don't apply to the answer: the caller then
/// shows the answer, as it shows the file's version when its pending edits don't apply to a
/// change read from disk, rather than sending them over another writer's change.
pub fn with_later_edits(sent: &WallpaperConfig, now: &WallpaperConfig, answer: &WallpaperConfig) -> Result<(WallpaperConfig, bool), String> {
    edits_on_top(&patch_between(sent, now), answer)
}

fn edits_on_top(later: &Patch, answer: &WallpaperConfig) -> Result<(WallpaperConfig, bool), String> {
    if later.is_empty() {
        return Ok((answer.clone(), false));
    }
    apply_patch(later, answer).map(|(config, _)| (config, true))
}

// MARK: the wallpaper's end

/// Answers one connection: reads its request, has `handle` answer it (an error reply for a line
/// that isn't one), and writes the reply.
pub fn answer<S: Read + Write>(stream: &mut S, handle: impl FnOnce(Request) -> Value) -> io::Result<()> {
    let reply = match read_request::<Request>(&mut BufReader::new(&mut *stream)) {
        Ok(req) => handle(req),
        Err(e) => serde_json::json!({ "error": e }),
    };
    write_line(stream, &reply.to_string())
}

struct Pending {
    request: Request,
    reply: Sender<Value>,
    /// Set by whichever side gets there first: the loop taking the request, or the client giving
    /// up on it. A request whose client was told "busy" is dropped instead of run late.
    taken: Arc<AtomicBool>,
}

/// Where the wallpaper's loop sends its answer to one request.
pub struct Reply(Sender<Value>);

impl Reply {
    pub fn send(self, answer: Value) {
        // the connection may be gone; there's nobody left to tell
        let _ = self.0.send(answer);
    }
}

/// The loop's end of the queue.
pub struct Inbox(Receiver<Pending>);

impl Inbox {
    /// The next request a client is still waiting for.
    pub fn try_next(&self) -> Option<(Request, Reply)> {
        while let Ok(p) = self.0.try_recv() {
            if !p.taken.swap(true, Ordering::SeqCst) {
                return Some((p.request, Reply(p.reply)));
            }
        }
        None
    }
}

/// The listener's end of the queue, one clone per connection.
#[derive(Clone)]
pub struct Outbox(Sender<Pending>);

pub fn queue() -> (Outbox, Inbox) {
    let (tx, rx) = channel();
    (Outbox(tx), Inbox(rx))
}

impl Outbox {
    /// Queues `request`, calls `wake` to rouse the loop, and waits up to `wait` for it to be taken
    /// and answered. Once the loop has taken a request it is answered whatever the wait, since
    /// what it does (a change, quitting) happens either way.
    pub fn deliver(&self, request: Request, wait: Duration, wake: impl FnOnce()) -> Value {
        let (tx, rx) = channel();
        let taken = Arc::new(AtomicBool::new(false));
        if self.0.send(Pending { request, reply: tx, taken: taken.clone() }).is_err() {
            return serde_json::json!({ "error": "Deep Field is quitting" });
        }
        wake();
        let gone = || serde_json::json!({ "error": "Deep Field quit before answering" });
        match rx.recv_timeout(wait) {
            Ok(v) => v,
            Err(RecvTimeoutError::Disconnected) => gone(),
            Err(RecvTimeoutError::Timeout) => {
                if taken.swap(true, Ordering::SeqCst) {
                    rx.recv().unwrap_or_else(|_| gone())
                } else {
                    busy()
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde::Deserialize;
    use std::net::{TcpListener, TcpStream};
    use std::time::Instant;

    #[derive(Debug, Deserialize, PartialEq)]
    #[serde(tag = "op", rename_all = "camelCase")]
    enum Req {
        Status,
        Pause { paused: bool },
        Note { text: String },
    }

    /// Hands out at most `n` bytes per read, the way a pipe delivers a message in pieces.
    struct Trickle<'a>(&'a [u8], usize);
    impl Read for Trickle<'_> {
        fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
            let n = self.1.min(buf.len()).min(self.0.len());
            buf[..n].copy_from_slice(&self.0[..n]);
            self.0 = &self.0[n..];
            Ok(n)
        }
    }

    fn read(bytes: &[u8]) -> Result<Req, String> {
        read_request(&mut BufReader::new(bytes))
    }

    #[test]
    fn requests_use_their_op_names() {
        let read = |s: &str| read_request::<Request>(&mut s.as_bytes());
        assert!(matches!(read("{\"op\":\"status\"}\n"), Ok(Request::Status)));
        assert!(matches!(read("{\"op\":\"config\"}\n"), Ok(Request::Config)));
        assert!(matches!(read("{\"op\":\"pause\",\"paused\":true}\n"), Ok(Request::Pause { paused: true })));
        assert!(matches!(read("{\"op\":\"quit\"}\n"), Ok(Request::Quit)));
        assert!(read("{\"op\":\"explode\"}\n").unwrap_err().starts_with("bad request:"));
        // what `send` writes is what the server reads back
        let body = serde_json::to_string(&Request::Pause { paused: false }).unwrap();
        assert!(matches!(read(&format!("{body}\n")), Ok(Request::Pause { paused: false })));
    }

    #[test]
    fn a_patch_goes_as_one_line_and_comes_back_whole() {
        use deepfield_core::config::{SceneKind, WallpaperConfig};
        let old = WallpaperConfig::default();
        let mut new = old.clone();
        new.set_scene(SceneKind::GasGiant);
        new.bloom = 0.7;
        new.palette.core = deepfield_core::palette::Rgb { r: 0.25, g: 0.5, b: 1.0 };
        let patch = deepfield_core::keys::patch_between(&old, &new);
        let body = serde_json::to_string(&Request::Patch { patch: patch.clone(), fade: 1.5, style: "warp".into() }).unwrap();
        assert!(!body.contains('\n'), "a line break would end the message early");
        assert!(body.starts_with("{\"op\":\"patch\""), "{body}");
        // read back in pieces, as a pipe may deliver it
        let line = format!("{body}\n");
        let mut r = BufReader::with_capacity(4, Trickle(line.as_bytes(), 3));
        match read_request::<Request>(&mut r) {
            Ok(Request::Patch { patch: got, fade, style }) => {
                assert_eq!((got.clone(), fade, style.as_str()), (patch, 1.5, "warp"));
                assert_eq!(deepfield_core::keys::apply_patch(&got, &old).unwrap().0, new);
            }
            other => panic!("{other:?}"),
        }
        // the patch is required: an empty request isn't taken for "change nothing"
        assert!(read_request::<Request>(&mut &b"{\"op\":\"patch\",\"fade\":0,\"style\":\"\"}\n"[..]).is_err());
        // and the reply carries the settings as they are now
        let reply = serde_json::json!({ "config": new, "warnings": ["bloom was changed to 2"] });
        let v = parse_reply(&format!("{reply}\n")).unwrap();
        assert_eq!(serde_json::from_value::<WallpaperConfig>(v["config"].clone()).unwrap(), new);
    }

    #[test]
    fn a_line_is_a_request() {
        assert_eq!(read(b"{\"op\":\"status\"}\n"), Ok(Req::Status));
        assert_eq!(read(b"{\"op\":\"pause\",\"paused\":true}\r\n"), Ok(Req::Pause { paused: true }));
        // a writer that closes before ending the line is still understood
        assert_eq!(read(b"{\"op\":\"status\"}"), Ok(Req::Status));
    }

    #[test]
    fn pieces_of_a_message_are_put_together() {
        let msg = b"{\"op\":\"note\",\"text\":\"hello there\"}\n";
        for n in [1, 2, 7, msg.len() - 1, msg.len()] {
            let mut r = BufReader::with_capacity(4, Trickle(msg, n));
            assert_eq!(read_request::<Req>(&mut r), Ok(Req::Note { text: "hello there".into() }), "{n} bytes at a time");
        }
        // cut off before the end of the JSON: an error reply, not a hang or a guess
        assert!(read(b"{\"op\":\"note\",\"te").unwrap_err().starts_with("bad request:"));
    }

    #[test]
    fn only_the_first_line_is_read() {
        let mut r = BufReader::new(&b"{\"op\":\"status\"}\n{\"op\":\"pause\",\"paused\":true}\n"[..]);
        assert_eq!(read_request::<Req>(&mut r), Ok(Req::Status));
        let mut rest = String::new();
        std::io::BufRead::read_line(&mut r, &mut rest).unwrap();
        assert_eq!(rest, "{\"op\":\"pause\",\"paused\":true}\n");
    }

    #[test]
    fn empty_and_malformed_lines_are_errors() {
        for bad in [&b""[..], b"\n", b"\r\n", b"   \n", b"not json\n", b"{}\n", b"{\"op\":\"nope\"}\n", b"[1]\n", b"{\"op\":\"status\"} x\n"] {
            let e = read(bad).unwrap_err();
            assert!(e.starts_with("bad request:"), "{:?}: {e}", String::from_utf8_lossy(bad));
        }
    }

    #[test]
    fn bytes_that_are_not_utf8_are_an_error() {
        let e = read(b"{\"op\":\"note\",\"text\":\"\xff\xfe\"}\n").unwrap_err();
        assert!(e.contains("UTF-8"), "{e}");
        assert!(!e.starts_with("bad request:"), "a read failure, not a parse failure: {e}");
    }

    fn note_line(len: usize) -> String {
        // `{"op":"note","text":"` and `"}` and the newline around the text
        let text = "x".repeat(len - 24);
        format!("{{\"op\":\"note\",\"text\":\"{text}\"}}\n")
    }

    #[test]
    fn lines_up_to_the_limit_are_read_whole() {
        for len in [256 << 10, MAX_LINE] {
            let line = note_line(len);
            assert_eq!(line.len(), len);
            assert!(matches!(read(line.as_bytes()), Ok(Req::Note { .. })), "{len} bytes");
        }
    }

    #[test]
    fn a_line_over_the_limit_is_refused() {
        for len in [MAX_LINE + 1, 2 << 20] {
            let e = read(note_line(len).as_bytes()).unwrap_err();
            assert!(e.contains("longer than 1 MB"), "{len} bytes: {e}");
        }
        // a line with no end at all stops at the limit too
        let mut endless = BufReader::new(std::io::repeat(b'x'));
        assert!(read_request::<Req>(&mut endless).unwrap_err().contains("longer than"));
    }

    #[test]
    fn replies() {
        assert_eq!(parse_reply("{\"ok\":true}\n").unwrap()["ok"], true);
        assert_eq!(parse_reply("{\"paused\":false,\"onDesktop\":true}").unwrap()["onDesktop"], true);
        assert_eq!(parse_reply("{\"error\":\"Deep Field is busy; try again\"}\n"), Err("Deep Field is busy; try again".into()));
        // an error that isn't text is not taken for one
        assert!(parse_reply("{\"error\":3}").is_ok());
        for bad in ["", "\n", "ok", "{"] {
            assert_eq!(parse_reply(bad), Err("Deep Field gave an answer this command doesn't understand".into()), "{bad:?}");
        }
    }

    // MARK: the queue

    #[test]
    fn a_request_the_client_gave_up_on_is_dropped() {
        let (out, inbox) = queue();
        // nobody takes it in time: the client hears "busy"
        assert_eq!(out.deliver(Request::Quit, Duration::from_millis(20), || {}), busy());
        // and the loop, coming to it late, never runs it
        assert!(inbox.try_next().is_none());
    }

    #[test]
    fn a_request_the_loop_took_is_answered_after_the_wait() {
        let (out, inbox) = queue();
        let mut looper = None;
        // The loop takes the request as it is woken, before the client starts waiting, and
        // answers only once the client's zero wait has run out.
        let answer = out.deliver(Request::Status, Duration::ZERO, || {
            let (_, reply) = inbox.try_next().expect("queued before the wake");
            looper = Some(std::thread::spawn(move || {
                std::thread::sleep(Duration::from_millis(50));
                reply.send(ok());
            }));
        });
        assert_eq!(answer, ok());
        // and it isn't handed to the loop a second time
        assert!(inbox.try_next().is_none());
        looper.unwrap().join().unwrap();
    }

    #[test]
    fn a_loop_that_is_gone_is_an_error() {
        let (out, inbox) = queue();
        drop(inbox);
        assert!(out.deliver(Request::Status, Duration::from_secs(1), || {})["error"].is_string());
    }

    // MARK: over a real connection

    /// A loopback TCP socket as the transport, standing in for the pipe or a Unix socket.
    struct Tcp(std::net::SocketAddr);
    impl Transport for Tcp {
        type Stream = TcpStream;
        fn connect(&self) -> io::Result<Option<TcpStream>> {
            match TcpStream::connect(self.0) {
                Ok(s) => Ok(Some(s)),
                Err(e) if e.kind() == io::ErrorKind::ConnectionRefused => Ok(None),
                Err(e) => Err(e),
            }
        }
    }

    /// A listener answering each connection on a thread of its own, and a loop answering Status.
    fn serve() -> Tcp {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let (out, inbox) = queue();
        std::thread::spawn(move || loop {
            while let Some((req, reply)) = inbox.try_next() {
                reply.send(match req {
                    Request::Status => serde_json::json!({ "paused": false, "onDesktop": true }),
                    _ => ok(),
                });
            }
            std::thread::sleep(Duration::from_millis(1));
        });
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let (out, mut stream) = (out.clone(), stream.unwrap());
                std::thread::spawn(move || {
                    let _ = answer(&mut stream, |req| out.deliver(req, Duration::from_secs(30), || {}));
                });
            }
        });
        Tcp(addr)
    }

    #[test]
    fn every_command_gets_an_answer() {
        let t = Arc::new(serve());
        for i in 0..200 {
            let r = send(&*t, &Request::Status);
            assert_eq!(r.as_ref().and_then(|r| r.as_ref().ok()).map(|v| v["onDesktop"].clone()), Some(true.into()), "#{i}: {r:?}");
        }
        let threads: Vec<_> = (0..8).map(|_| {
            let t = t.clone();
            std::thread::spawn(move || (0..25).filter(|_| !matches!(send(&*t, &Request::Status), Some(Ok(_)))).count())
        }).collect();
        assert_eq!(threads.into_iter().map(|h| h.join().unwrap()).sum::<usize>(), 0);
    }

    #[test]
    fn an_oversized_request_is_refused_and_the_next_one_answered() {
        let t = serve();
        let mut s = t.connect().unwrap().unwrap();
        let line = note_line(2 << 20);
        // the server stops reading at the limit, so the rest of the write may fail
        let _ = s.write_all(line.as_bytes());
        let mut reply = String::new();
        let _ = BufReader::new(&mut s).read_line(&mut reply);
        assert!(reply.is_empty() || parse_reply(&reply).unwrap_err().contains("longer than"), "{reply}");
        assert!(matches!(send(&t, &Request::Status), Some(Ok(_))));
    }

    #[test]
    fn a_stalled_client_holds_up_nobody() {
        let t = serve();
        let _stalled = t.connect().unwrap().unwrap();
        let start = Instant::now();
        assert!(matches!(send(&t, &Request::Status), Some(Ok(_))));
        assert!(start.elapsed() < Duration::from_secs(5));
    }

    #[test]
    fn nothing_listening_is_not_running() {
        let addr = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap();
        assert!(send(&Tcp(addr), &Request::Status).is_none());
    }

    // MARK: sending from a thread of its own

    #[test]
    fn a_request_sent_in_the_background_is_answered() {
        let t = serve();
        let addr = t.0;
        let sending = Sending::start(t, Request::Status, Duration::from_secs(10));
        let start = Instant::now();
        let answer = loop {
            if let Some(a) = sending.try_answer() {
                break a;
            }
            assert!(start.elapsed() < Duration::from_secs(10));
            std::thread::sleep(Duration::from_millis(1));
        };
        assert_eq!(answer.unwrap().unwrap()["onDesktop"], true);
        // and waited for
        let answer = Sending::start(Tcp(addr), Request::Status, Duration::from_secs(10)).wait();
        assert_eq!(answer.unwrap().unwrap()["onDesktop"], true);
    }

    #[test]
    fn a_wallpaper_that_never_answers_is_given_up_on() {
        // connections are taken and held, and nothing is ever written back
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        std::thread::spawn(move || {
            let held: Vec<_> = listener.incoming().collect();
            drop(held);
        });
        let limit = Duration::from_millis(200);
        let sending = Sending::start(Tcp(addr), Request::Status, limit);
        assert!(sending.try_answer().is_none(), "no answer yet, and not late yet");
        let start = Instant::now();
        let e = sending.wait().unwrap().unwrap_err();
        assert!(start.elapsed() < limit + Duration::from_millis(500), "{:?}", start.elapsed());
        assert_eq!(e, "Deep Field didn't answer within 1 second");
        // polled past the deadline, the same
        let sending = Sending::start(Tcp(addr), Request::Status, Duration::from_millis(1));
        std::thread::sleep(Duration::from_millis(20));
        assert!(sending.try_answer().unwrap().unwrap().unwrap_err().starts_with("Deep Field didn't answer within"));
        let late = Sending { reply: channel().1, deadline: Instant::now(), limit: Duration::from_millis(2500) }.late();
        assert_eq!(late.unwrap().unwrap_err(), "Deep Field didn't answer within 3 seconds");
    }

    #[test]
    fn a_cap_cuts_the_wait_short() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        std::thread::spawn(move || {
            let held: Vec<_> = listener.incoming().collect();
            drop(held);
        });
        let start = Instant::now();
        let sending = Sending::start(Tcp(addr), Request::Status, Duration::from_secs(30));
        let e = sending.wait_until(start + Duration::from_millis(100)).unwrap().unwrap_err();
        assert!(start.elapsed() < Duration::from_secs(2), "{:?}", start.elapsed());
        assert_eq!(e, "Deep Field didn't answer in time");
        // a cap already past doesn't wait at all
        let start = Instant::now();
        assert!(Sending::start(Tcp(addr), Request::Status, Duration::from_secs(30)).wait_until(start).unwrap().is_err());
        assert!(start.elapsed() < Duration::from_millis(500));
        // an answer that is already there is still taken at a past cap
        assert_eq!(Sending::answered(Some(Ok(ok()))).wait_until(start).unwrap().unwrap(), ok());
    }

    #[test]
    fn later_edits_that_dont_apply_leave_the_answer_showing() {
        let answer = WallpaperConfig::default();
        let mut bad = Patch::new();
        bad.insert("scene".into(), Value::from("no such scene"));
        assert!(edits_on_top(&bad, &answer).unwrap_err().contains("no scene called"));
        // and with nothing later, the answer with nothing pending
        assert_eq!(edits_on_top(&Patch::new(), &answer), Ok((answer.clone(), false)));
    }

    #[test]
    fn nothing_listening_in_the_background_is_not_running() {
        let addr = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap();
        assert!(Sending::start(Tcp(addr), Request::Status, Duration::from_secs(10)).wait().is_none());
        assert!(matches!(Sending::answered(None).try_answer(), Some(None)));
    }

    #[test]
    fn edits_made_while_a_change_was_out_stay_on_top_of_the_answer() {
        use deepfield_core::config::SceneKind;
        let base = WallpaperConfig::default();
        let mut sent = base.clone();
        sent.bloom = 0.7;
        // the wallpaper saved the change, and another writer's change with it
        let mut answer = sent.clone();
        answer.lock_screen_still = true;
        // nothing changed since: the answer is the settings now, with nothing pending
        assert_eq!(with_later_edits(&sent, &sent, &answer), Ok((answer.clone(), false)));
        // the window moved on meanwhile: its later edits go on top, still to be sent
        let mut now = sent.clone();
        now.set_scene(SceneKind::GasGiant);
        now.fps = 30;
        let (config, pending) = with_later_edits(&sent, &now, &answer).unwrap();
        assert!(pending);
        assert_eq!((config.scene, config.fps), (SceneKind::GasGiant, 30));
        assert!(config.lock_screen_still, "the other writer's change is kept");
    }
}
