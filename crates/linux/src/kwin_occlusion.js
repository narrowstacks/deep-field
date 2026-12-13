// Deep Field's window feed on KWin (crates/linux/src/kwin.rs loads it). A Wayland client cannot see
// other windows, and KWin keeps answering frame callbacks for a covered surface, so this script
// sends the wallpaper the windows on the current desktop and activity whenever they change, in
// logical pixels as "x,y,w,h;x,y,w,h". The wallpaper's own surfaces and translucent windows are
// left out, since neither hides it. kwin.rs fills in SERVICE and PID.

const SERVICE = "__SERVICE__";
const PID = __PID__;

function shows(w) {
    if (w.pid === PID || w.deleted || w.minimized || w.desktopWindow || w.dock || w.opacity < 1) {
        return false;
    }
    if (!(w.normalWindow || w.dialog || w.utility)) {
        return false;
    }
    const desk = workspace.currentDesktop.id;
    if (!w.onAllDesktops && !w.desktops.some(d => d.id === desk)) {
        return false;
    }
    return w.activities.length === 0 || w.activities.includes(workspace.currentActivity);
}

function windows() {
    return workspace.windowList()
        .filter(shows)
        .map(w => {
            const g = w.frameGeometry;
            return [g.x, g.y, g.width, g.height].map(Math.round).join(",");
        })
        .join(";");
}

let last = null;

function report() {
    const now = windows();
    if (now !== last) {
        last = now;
        callDBus(SERVICE, "/org/deepfield/Occlusion", "org.deepfield.Occlusion", "Windows", now);
    }
}

function watch(w) {
    w.frameGeometryChanged.connect(report);
    w.minimizedChanged.connect(report);
    w.desktopsChanged.connect(report);
    w.activitiesChanged.connect(report);
    w.fullScreenChanged.connect(report);
    w.opacityChanged.connect(report);
}

workspace.windowList().forEach(watch);
workspace.windowAdded.connect(w => {
    watch(w);
    report();
});
workspace.windowRemoved.connect(report);
workspace.currentDesktopChanged.connect(report);
workspace.currentActivityChanged.connect(report);
report();
