//! Which windows hide the wallpaper on KWin's Wayland session. A Wayland client cannot list other
//! windows, and KWin answers frame callbacks for covered surfaces too (bug 467032), so the wallpaper
//! loads a small KWin script (`kwin_occlusion.js`) through KWin's scripting service. The script
//! calls back on the session bus with the windows on the current desktop whenever they change, and
//! the covered-display check (`visibility::uncovered`) cuts them out of each display as on X11.
//!
//! The script names this connection's unique bus name and this process, so it reports only to
//! this copy and leaves out its surfaces. It is unloaded when the feed is dropped, and a copy left
//! by a run that did not quit is replaced on the next start.

use std::sync::{Arc, Mutex};

use zbus::blocking::{Connection, Proxy};

use super::rect::Rect;
use super::Waker;

const PLUGIN: &str = "deepfield-occlusion";
const PATH: &str = "/org/deepfield/Occlusion";
const KWIN: &str = "org.kde.KWin";

type Windows = Arc<Mutex<Option<Vec<Rect>>>>;

pub struct KwinFeed {
    conn: Connection,
    windows: Windows,
}

impl KwinFeed {
    /// Loads and runs the script, or none when KWin is not on the session bus or refuses it.
    pub fn start(wake: Waker) -> Option<KwinFeed> {
        let conn = Connection::session().ok()?;
        let kwin_owner = conn
            .call_method(Some("org.freedesktop.DBus"), "/org/freedesktop/DBus", Some("org.freedesktop.DBus"), "GetNameOwner",
                         &(KWIN,))
            .ok()?
            .body()
            .deserialize::<String>()
            .ok()?;
        let windows: Windows = Arc::new(Mutex::new(None));
        conn.object_server().at(PATH, Occlusion { windows: windows.clone(), wake, kwin: kwin_owner }).ok()?;
        let service = conn.unique_name()?.to_string();
        let script = include_str!("kwin_occlusion.js")
            .replace("__SERVICE__", &service)
            .replace("__PID__", &std::process::id().to_string());
        let path = super::runtime_dir().join("kwin-occlusion.js");
        if let Err(e) = std::fs::write(&path, script) {
            log_warn!("couldn't write the KWin script {}: {e}", path.display());
            return None;
        }
        let scripting = Proxy::new(&conn, KWIN, "/Scripting", "org.kde.kwin.Scripting").ok()?;
        let _: zbus::Result<bool> = scripting.call("unloadScript", &(PLUGIN,));
        let id: i32 = scripting
            .call("loadScript", &(path.to_string_lossy().as_ref(), PLUGIN))
            .map_err(|e| log_warn!("KWin didn't load the window script: {e}"))
            .ok()?;
        if id < 0 {
            log_warn!("KWin didn't load the window script ({id})");
            return None;
        }
        let run = Proxy::new(&conn, KWIN, format!("/Scripting/Script{id}"), "org.kde.kwin.Script")
            .and_then(|p| p.call::<_, _, ()>("run", &()));
        if let Err(e) = run {
            log_warn!("KWin didn't run the window script: {e}");
            let _: zbus::Result<bool> = scripting.call("unloadScript", &(PLUGIN,));
            return None;
        }
        log_info!("following KWin's windows through a script, for when windows cover the wallpaper");
        Some(KwinFeed { conn, windows })
    }

    /// The windows that hide the desktop, in logical pixels; none until the script first reports.
    pub fn windows(&self) -> Option<Vec<Rect>> {
        self.windows.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }
}

impl Drop for KwinFeed {
    fn drop(&mut self) {
        if let Ok(scripting) = Proxy::new(&self.conn, KWIN, "/Scripting", "org.kde.kwin.Scripting") {
            let _: zbus::Result<bool> = scripting.call("unloadScript", &(PLUGIN,));
        }
    }
}

struct Occlusion {
    windows: Windows,
    wake: Waker,
    /// KWin's unique bus name: reports from anyone else are ignored.
    kwin: String,
}

#[zbus::interface(name = "org.deepfield.Occlusion")]
impl Occlusion {
    fn windows(&self, list: String, #[zbus(header)] header: zbus::message::Header<'_>) {
        if header.sender().map(|s| s.as_str()) != Some(self.kwin.as_str()) {
            return;
        }
        *self.windows.lock().unwrap_or_else(|e| e.into_inner()) = Some(parse(&list));
        self.wake.wake();
    }
}

/// "x,y,w,h;x,y,w,h" into rectangles, skipping any part that doesn't read.
fn parse(list: &str) -> Vec<Rect> {
    list.split(';')
        .filter_map(|r| {
            let n: Vec<i64> = r.split(',').map(|v| v.trim().parse().ok()).collect::<Option<_>>()?;
            match n[..] {
                [x, y, w, h] if w > 0 && h > 0 => Some(Rect { x: x as i32, y: y as i32, w: w as u32, h: h as u32 }),
                _ => None,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_scripts_list_reads_as_rectangles() {
        assert_eq!(parse(""), vec![]);
        assert_eq!(parse("0,0,2752,1100;-5,10,40,30"),
                   vec![Rect { x: 0, y: 0, w: 2752, h: 1100 }, Rect { x: -5, y: 10, w: 40, h: 30 }]);
        // a window with no size, and text that isn't a rectangle, are skipped
        assert_eq!(parse("1,2,0,4;junk;1,2,3"), vec![]);
    }
}
