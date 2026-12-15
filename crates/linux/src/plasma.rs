//! The wallpaper as a Plasma wallpaper plugin, so Plasma draws its icons and widgets over it. A
//! layer surface can't do that: plasmashell's desktop is a surface on the same background layer,
//! and KWin puts ours above it.
//!
//! The plugin (`crates/linux/plasma/`, installed into `~/.local/share/plasma/wallpapers` at start)
//! is QML only. Each display's copy asks this process for frames over HTTP on 127.0.0.1, naming its
//! screen, its place in the compositor's logical space and its size in pixels. A display's first
//! request makes a screen for it here: an offscreen view (`View::offscreen`) that `Screens` draws
//! like any other, at the shaded size, and that `publish` hands back. A request waits until there
//! is a frame newer than the one that display was last given (a long poll), or two seconds. A
//! display that stops asking (another wallpaper plugin chosen) stops being drawn.
//!
//! The plugin is selected through plasmashell's scripting service when the wallpaper shows on the
//! desktop, after writing the server's port, a token that keeps other programs from asking, and the
//! picture each desktop had, which the plugin shows while Deep Field isn't running. Hiding the
//! wallpaper or quitting selects each desktop's old plugin again.

use std::cell::{Cell, RefCell};
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use zbus::blocking::{Connection, Proxy};

use super::backend::Happening;
use super::kwin::KwinFeed;
use super::rect::Rect;
use super::Waker;

pub const PLUGIN: &str = "org.deepfield.wallpaper";

/// How long a request waits for a newer frame before it is given the same one again.
const LONG_POLL: Duration = Duration::from_secs(2);
/// A display that hasn't asked for this long no longer shows the plugin.
const STALE: Duration = Duration::from_secs(5);

/// A display as its plugin describes it.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Key {
    name: String,
    /// In the compositor's logical pixels, as KWin's windows are.
    rect: Rect,
    /// In physical pixels.
    pixels: (u32, u32),
}

struct Slot {
    key: Key,
    asked: Instant,
    /// The newest frame, as a PPM file, and its number.
    frame: Option<Arc<Vec<u8>>>,
    seq: u64,
    /// The number of the frame this display was last given.
    served: u64,
    surface: Option<u32>,
}

struct Shared {
    slots: Mutex<Vec<Slot>>,
    fresh: Condvar,
}

impl Shared {
    fn slots(&self) -> MutexGuard<'_, Vec<Slot>> {
        self.slots.lock().unwrap_or_else(|e| e.into_inner())
    }
}

pub struct Plasma {
    shared: Arc<Shared>,
    port: u16,
    token: String,
    conn: Connection,
    kwin: Option<KwinFeed>,
    /// Whether our plugin is selected, and each desktop's plugin before it was.
    selected: RefCell<Option<Vec<(String, String)>>>,
    /// The displays as `monitors` last listed them, for `Happening::DisplaysChanged`.
    listed: RefCell<Vec<Rect>>,
    next_id: Cell<u32>,
}

impl Plasma {
    /// Installs the plugin and starts the frame server. An error outside Plasma.
    pub fn connect(wake: &Waker) -> Result<Plasma, String> {
        let conn = Connection::session().map_err(|e| e.to_string())?;
        evaluate(&conn, "print('ok')").map_err(|e| format!("no plasmashell ({e})"))?;
        install_package().map_err(|e| format!("couldn't install the Plasma wallpaper plugin: {e}"))?;
        let listener = TcpListener::bind(("127.0.0.1", 0)).map_err(|e| e.to_string())?;
        let port = listener.local_addr().map_err(|e| e.to_string())?.port();
        let token = token();
        let shared = Arc::new(Shared { slots: Mutex::new(Vec::new()), fresh: Condvar::new() });
        {
            let (shared, token, wake) = (shared.clone(), token.clone(), wake.clone());
            std::thread::Builder::new()
                .name("deepfield-frames".into())
                .spawn(move || serve(listener, shared, token, wake))
                .map_err(|e| e.to_string())?;
        }
        log_info!("drawing through the Plasma wallpaper plugin (frames on 127.0.0.1:{port})");
        let plasma = Plasma {
            shared,
            port,
            token,
            conn,
            kwin: KwinFeed::start(wake.clone()),
            selected: RefCell::new(None),
            listed: RefCell::new(Vec::new()),
            next_id: Cell::new(1),
        };
        Ok(plasma)
    }

    /// Show on Desktop: selects the plugin on every desktop, or each desktop's own again.
    pub fn set_on_desktop(&self, on: bool) {
        let mut selected = self.selected.borrow_mut();
        if on && selected.is_none() {
            match select(&self.conn, self.port, &self.token) {
                Ok(before) => *selected = Some(before),
                Err(e) => log_error!("couldn't select the Plasma wallpaper plugin: {e}"),
            }
        } else if !on {
            if let Some(before) = selected.take() {
                restore(&self.conn, &before);
            }
        }
    }

    /// The displays whose plugin asked lately, and whether the list changed since the last call.
    pub fn poll_events(&self) -> Vec<Happening> {
        let now = self.monitors();
        let mut listed = self.listed.borrow_mut();
        if *listed != now {
            *listed = now;
            return vec![Happening::DisplaysChanged];
        }
        Vec::new()
    }

    /// The displays whose plugin asked within `STALE`, in order of position.
    pub fn monitors(&self) -> Vec<Rect> {
        let mut slots = self.shared.slots();
        slots.retain(|s| s.asked.elapsed() < STALE);
        let mut list: Vec<Rect> = slots.iter().map(|s| s.key.rect).collect();
        list.sort_by_key(|r| (r.x, r.y));
        list.dedup();
        list
    }

    pub fn primary_size(&self) -> Option<(u32, u32)> {
        let slots = self.shared.slots();
        slots.iter().min_by_key(|s| (s.key.rect.x, s.key.rect.y)).map(|s| s.key.pixels)
    }

    /// An offscreen screen for the display at `m`: its id and size in pixels.
    pub fn make_surface(&self, m: Rect) -> Result<(u32, (u32, u32)), String> {
        let mut slots = self.shared.slots();
        let slot = slots.iter_mut().find(|s| s.key.rect == m).ok_or("the display stopped asking for frames")?;
        let id = self.next_id.get();
        self.next_id.set(id + 1);
        slot.surface = Some(id);
        log_info!("Plasma wallpaper frames {id} for {} at {},{} ({}x{} pixels)", slot.key.name, m.x, m.y, slot.key.pixels.0,
                  slot.key.pixels.1);
        Ok((id, slot.key.pixels))
    }

    pub fn destroy_surface(&self, id: u32) {
        for s in self.shared.slots().iter_mut().filter(|s| s.surface == Some(id)) {
            s.surface = None;
        }
    }

    /// Keep at most one unconsumed animation frame per display. The server advances
    /// served when it takes the frame, before writing it to the socket.
    pub fn frame_pending(&self, id: u32) -> bool {
        self.shared.slots().iter().any(|s| s.surface == Some(id) && s.seq > s.served && s.frame.is_some())
    }

    /// A frame drawn for screen `id`: `w`x`h` cells of RGBA, already gamma encoded.
    pub fn publish(&self, id: u32, w: u32, h: u32, rgba: &[u8]) {
        let ppm = Arc::new(ppm(w, h, rgba));
        let mut slots = self.shared.slots();
        if let Some(s) = slots.iter_mut().find(|s| s.surface == Some(id)) {
            s.frame = Some(ppm);
            s.seq += 1;
        }
        drop(slots);
        self.shared.fresh.notify_all();
    }

    /// For each screen, whether any of it shows: its plugin still asks, and KWin's windows leave
    /// some of it uncovered.
    pub fn uncovered(&self, screens: &[(u32, Rect, bool)]) -> Vec<bool> {
        let asking: Vec<bool> = {
            let slots = self.shared.slots();
            screens.iter().map(|(id, _, _)| slots.iter().any(|s| s.surface == Some(*id) && s.asked.elapsed() < STALE)).collect()
        };
        match self.kwin.as_ref().and_then(KwinFeed::windows) {
            Some(windows) => {
                let monitors: Vec<Rect> = screens.iter().map(|s| s.1).collect();
                super::visibility::uncovered(&monitors, &windows).into_iter().zip(asking).map(|(a, b)| a && b).collect()
            }
            None => asking,
        }
    }
}

impl Drop for Plasma {
    fn drop(&mut self) {
        self.set_on_desktop(false);
    }
}

/// Whether this looks like a Plasma session, where the plugin is the way to draw.
pub fn session() -> bool {
    std::env::var("XDG_CURRENT_DESKTOP").is_ok_and(|d| d.split(':').any(|p| p.eq_ignore_ascii_case("KDE")))
}

// MARK: the frame server

fn serve(listener: TcpListener, shared: Arc<Shared>, token: String, wake: Waker) {
    for stream in listener.incoming().flatten() {
        let (shared, token, wake) = (shared.clone(), token.clone(), wake.clone());
        let _ = std::thread::Builder::new().name("deepfield-frame".into()).spawn(move || {
            if let Err(e) = answer(stream, &shared, &token, &wake) {
                log_debug!("frame connection closed: {e}");
            }
        });
    }
}

/// Answers one connection's requests (the plugin keeps it open between frames).
fn answer(stream: TcpStream, shared: &Shared, token: &str, wake: &Waker) -> std::io::Result<()> {
    stream.set_read_timeout(Some(Duration::from_secs(60)))?;
    let mut out = stream.try_clone()?;
    let mut reader = BufReader::new(stream);
    loop {
        let mut line = String::new();
        if reader.read_line(&mut line)? == 0 {
            return Ok(());
        }
        // the headers, which say nothing this needs
        loop {
            let mut header = String::new();
            if reader.read_line(&mut header)? == 0 || header.trim().is_empty() {
                break;
            }
        }
        let path = line.split_whitespace().nth(1).unwrap_or("");
        let frame = match request(path, token) {
            Some(key) => wait_for_frame(shared, key, wake),
            None => {
                out.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\n\r\n")?;
                continue;
            }
        };
        match frame {
            Some(f) => {
                write!(out, "HTTP/1.1 200 OK\r\nContent-Type: image/x-portable-pixmap\r\nCache-Control: no-store\r\n\
                             Content-Length: {}\r\n\r\n", f.len())?;
                out.write_all(&f)?;
            }
            None => out.write_all(b"HTTP/1.1 503 Service Unavailable\r\nContent-Length: 0\r\n\r\n")?,
        }
        out.flush()?;
    }
}

/// The display a request path asks for, or none when it isn't a frame request with our token.
fn request(path: &str, token: &str) -> Option<Key> {
    let (route, query) = path.split_once('?')?;
    if route != format!("/{token}/frame") {
        return None;
    }
    let get = |name: &str| {
        query.split('&').find_map(|kv| kv.split_once('=').filter(|(k, _)| *k == name).map(|(_, v)| percent_decode(v)))
    };
    let int = |name: &str| get(name)?.parse::<i64>().ok();
    let (w, h, pw, ph) = (int("w")?, int("h")?, int("pw")?, int("ph")?);
    let positive = |v: i64| (1..=16384).contains(&v).then_some(v as u32);
    Some(Key {
        name: get("screen").unwrap_or_default(),
        rect: Rect { x: int("x")? as i32, y: int("y")? as i32, w: positive(w)?, h: positive(h)? },
        pixels: (positive(pw)?, positive(ph)?),
    })
}

fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        let hex = || std::str::from_utf8(b.get(i + 1..i + 3)?).ok().and_then(|h| u8::from_str_radix(h, 16).ok());
        match (b[i], hex()) {
            (b'%', Some(v)) => {
                out.push(v);
                i += 3;
            }
            (b'+', _) => {
                out.push(b' ');
                i += 1;
            }
            (c, _) => {
                out.push(c);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// A frame newer than the one this display was last given, or after `LONG_POLL` the newest there
/// is (none before the first). A display asking for the first time wakes the loop to make it a
/// screen.
fn wait_for_frame(shared: &Shared, key: Key, wake: &Waker) -> Option<Arc<Vec<u8>>> {
    let deadline = Instant::now() + LONG_POLL;
    let mut slots = shared.slots();
    match slots.iter_mut().find(|s| s.key == key) {
        Some(s) => s.asked = Instant::now(),
        None => {
            // a display that changed size or moved replaces its old entry
            slots.retain(|s| s.key.name != key.name || key.name.is_empty());
            slots.push(Slot { key: key.clone(), asked: Instant::now(), frame: None, seq: 0, served: 0, surface: None });
            wake.wake();
        }
    }
    loop {
        let slot = slots.iter_mut().find(|s| s.key == key)?;
        let now = Instant::now();
        if (slot.seq > slot.served && slot.frame.is_some()) || now >= deadline {
            slot.served = slot.seq;
            slot.asked = now;
            return slot.frame.clone();
        }
        slots = shared.fresh.wait_timeout(slots, deadline - now).unwrap_or_else(|e| e.into_inner()).0;
    }
}

/// `w`x`h` RGBA as a binary PPM (P6), which Qt reads without a plugin and fast.
fn ppm(w: u32, h: u32, rgba: &[u8]) -> Vec<u8> {
    let header = format!("P6\n{w} {h}\n255\n");
    let mut out = Vec::with_capacity(header.len() + (w * h * 3) as usize);
    out.extend_from_slice(header.as_bytes());
    for p in rgba.as_chunks::<4>().0.iter().take((w * h) as usize) {
        out.extend_from_slice(&p[..3]);
    }
    out
}

/// 32 hex digits from the kernel's random source.
fn token() -> String {
    let mut bytes = [0u8; 16];
    if let Ok(mut f) = std::fs::File::open("/dev/urandom") {
        let _ = std::io::Read::read_exact(&mut f, &mut bytes);
    }
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

// MARK: plasmashell

fn evaluate(conn: &Connection, script: &str) -> Result<String, String> {
    let shell = Proxy::new(conn, "org.kde.plasmashell", "/PlasmaShell", "org.kde.PlasmaShell").map_err(|e| e.to_string())?;
    shell.call("evaluateScript", &(script,)).map_err(|e| e.to_string())
}

/// A JavaScript string literal.
fn js(s: &str) -> String {
    serde_json::to_string(s).unwrap_or_else(|_| "\"\"".into())
}

/// Selects the plugin on every desktop (each activity's and display's), after writing where the
/// frames are and the picture each had. Each desktop's id and plugin before.
fn select(conn: &Connection, port: u16, token: &str) -> Result<Vec<(String, String)>, String> {
    let saved = load_before();
    let script = format!(
        r#"var out = [];
desktops().forEach(function (d) {{
    var before = d.wallpaperPlugin;
    var picture = "";
    if (before === "org.kde.image") {{
        d.currentConfigGroup = ["Wallpaper", "org.kde.image", "General"];
        picture = d.readConfig("Image") || "";
    }}
    d.currentConfigGroup = ["Wallpaper", {plugin}, "General"];
    d.writeConfig("Port", {port});
    d.writeConfig("Token", {token});
    if (before !== {plugin}) {{
        d.writeConfig("Fallback", picture);
        d.wallpaperPlugin = {plugin};
    }}
    d.reloadConfig();
    out.push(d.id + "\t" + before);
}});
print(out.join("\n"));"#,
        plugin = js(PLUGIN),
        token = js(token),
    );
    let before: Vec<(String, String)> = evaluate(conn, &script)?
        .lines()
        .filter_map(|l| l.split_once('\t'))
        .map(|(id, plugin)| {
            // ours already (a run that didn't quit): what it replaced, as saved then
            let plugin = if plugin == PLUGIN {
                saved.iter().find(|(i, _)| i == id).map_or("org.kde.image", |(_, p)| p.as_str()).to_string()
            } else {
                plugin.to_string()
            };
            (id.to_string(), plugin)
        })
        .collect();
    save_before(&before);
    log_info!("selected the Plasma wallpaper plugin on {} desktop(s)", before.len());
    Ok(before)
}

/// Selects each desktop's plugin from before again (its settings were kept under its own name).
fn restore(conn: &Connection, before: &[(String, String)]) {
    let body: String = before
        .iter()
        .map(|(id, plugin)| format!("var d = desktopById({id}); if (d && d.wallpaperPlugin === {ours}) d.wallpaperPlugin = {plugin};\n",
                                    id = id.parse::<u32>().unwrap_or(0), ours = js(PLUGIN), plugin = js(plugin)))
        .collect();
    match evaluate(conn, &body) {
        Ok(_) => {
            log_info!("selected each desktop's own wallpaper plugin again");
            let _ = std::fs::remove_file(before_path());
        }
        Err(e) => log_error!("couldn't select the desktops' own wallpaper plugins again: {e}"),
    }
}

fn before_path() -> std::path::PathBuf {
    // beside the settings, so a run that didn't quit still knows what to put back
    deepfield_core::config_store::dir().join("plasma-wallpapers.json")
}

fn save_before(before: &[(String, String)]) {
    if let Ok(text) = serde_json::to_string(before) {
        let _ = std::fs::write(before_path(), text);
    }
}

fn load_before() -> Vec<(String, String)> {
    std::fs::read_to_string(before_path()).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
}

// MARK: the package

/// The package's files, with the words a person sees filled in from the Fluent files.
fn package_files() -> Vec<(&'static str, String)> {
    let text = |id: &str| serde_json::to_string(&deepfield_core::text::text(id)).unwrap_or_default();
    vec![
        ("metadata.json", include_str!("../plasma/metadata.json")
            .replace("\"{DESCRIPTION}\"", &text("host-linux-plasma-plugin-description"))
            .replace("{VERSION}", deepfield_desktop::version())),
        ("contents/config/main.xml", include_str!("../plasma/contents/config/main.xml").to_string()),
        ("contents/ui/main.qml", include_str!("../plasma/contents/ui/main.qml").to_string()),
        ("contents/ui/config.qml", include_str!("../plasma/contents/ui/config.qml")
            .replace("\"{CONFIG_NOTE}\"", &text("host-linux-plasma-plugin-settings"))),
    ]
}

/// Writes the package into the user's Plasma wallpapers folder where it differs.
fn install_package() -> std::io::Result<()> {
    let data = std::env::var_os("XDG_DATA_HOME")
        .map(std::path::PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| std::env::var_os("HOME").map(|h| std::path::PathBuf::from(h).join(".local/share")))
        .ok_or_else(|| std::io::Error::other("HOME is not set"))?;
    let root = data.join("plasma/wallpapers").join(PLUGIN);
    for (path, contents) in package_files() {
        let file = root.join(path);
        if std::fs::read_to_string(&file).is_ok_and(|now| now == contents) {
            continue;
        }
        std::fs::create_dir_all(file.parent().expect("a file in the package"))?;
        std::fs::write(&file, contents)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_frame_request_names_its_display() {
        let key = request("/abc/frame?screen=DP%2D1&x=-10&y=0&w=2752&h=1152&pw=3440&ph=1440&n=7", "abc").unwrap();
        assert_eq!(key, Key { name: "DP-1".into(), rect: Rect { x: -10, y: 0, w: 2752, h: 1152 }, pixels: (3440, 1440) });
        // another token, another path, or a size out of range
        assert!(request("/xyz/frame?screen=a&x=0&y=0&w=1&h=1&pw=1&ph=1", "abc").is_none());
        assert!(request("/abc/other?screen=a&x=0&y=0&w=1&h=1&pw=1&ph=1", "abc").is_none());
        assert!(request("/abc/frame?screen=a&x=0&y=0&w=0&h=1&pw=1&ph=1", "abc").is_none());
    }

    #[test]
    fn frames_are_binary_ppm_without_alpha() {
        let out = ppm(2, 1, &[1, 2, 3, 255, 4, 5, 6, 255]);
        assert_eq!(out, b"P6\n2 1\n255\n\x01\x02\x03\x04\x05\x06");
    }

    #[test]
    fn the_package_has_its_words_filled_in() {
        for (path, contents) in package_files() {
            assert!(!contents.contains("{DESCRIPTION}") && !contents.contains("{CONFIG_NOTE}") && !contents.contains("{VERSION}"),
                    "{path}");
            if path.ends_with(".json") {
                serde_json::from_str::<serde_json::Value>(&contents).unwrap();
            }
        }
    }
}
