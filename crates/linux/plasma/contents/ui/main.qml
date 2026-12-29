// Deep Field as a Plasma wallpaper. The deepfield-wallpaper process draws each display's frame at
// the shaded size (one cell per square of pixel-size pixels) and serves it on 127.0.0.1; this page
// asks for the next frame as soon as one shows, and scales the cells up with nearest-neighbor
// filtering, centered, exactly as the wallpaper's own present pass does. Plasma draws the icons and
// widgets over it. With no frames for a few seconds (Deep Field not running) the picture the
// desktop had before shows instead. crates/linux/src/plasma.rs installs this package and writes
// Port, Token and Fallback before it selects the plugin.

import QtQuick
import QtQuick.Window
import org.kde.plasma.plasmoid

WallpaperItem {
    id: root

    readonly property int port: root.configuration.Port
    readonly property string token: root.configuration.Token
    readonly property string fallback: root.configuration.Fallback
    // the window's ratio is the fractional scale (1.25); the screen's is rounded up to a whole
    // number, but is all there is before the window exists, and on Qt 6.10, whose windows don't
    // give QML theirs
    readonly property real dpr: root.Window.window?.devicePixelRatio || Screen.devicePixelRatio
    // a frame came in the last few seconds
    property bool live: false
    property int requests: 0
    // the frame to ask for again after a failed request
    property Image pending: a

    clip: true

    Rectangle {
        anchors.fill: parent
        color: "black"
    }

    Image {
        anchors.fill: parent
        visible: !root.live && root.fallback !== ""
        source: root.fallback === "" ? "" : (root.fallback.indexOf("://") >= 0 ? root.fallback : "file://" + root.fallback)
        fillMode: Image.PreserveAspectCrop
        asynchronous: true
    }

    // Two frames, so the one showing stays until the next has loaded.
    component Frame: Image {
        // each cell is px physical pixels, and the cells overhang the display by under one cell
        readonly property int px: Math.max(1, Math.ceil(root.width * root.dpr / Math.max(1, implicitWidth)))
        width: implicitWidth * px / root.dpr
        height: implicitHeight * px / root.dpr
        x: (root.width - width) / 2
        y: (root.height - height) / 2
        smooth: false
        mipmap: false
        cache: false
        asynchronous: true
        visible: false
        onStatusChanged: root.arrived(this)
    }

    Frame { id: a }
    Frame { id: b }

    function other(img) {
        return img === a ? b : a;
    }

    function frameUrl() {
        requests += 1;
        return "http://127.0.0.1:" + port + "/" + token + "/frame"
            + "?screen=" + encodeURIComponent(Screen.name)
            + "&x=" + Screen.virtualX + "&y=" + Screen.virtualY
            + "&w=" + Math.round(width) + "&h=" + Math.round(height)
            + "&pw=" + Math.round(width * dpr) + "&ph=" + Math.round(height * dpr)
            + "&n=" + requests;
    }

    function load(img) {
        pending = img;
        if (port > 0 && token !== "" && width > 0 && height > 0) {
            img.source = frameUrl();
        } else {
            retry.restart();
        }
    }

    function arrived(img) {
        if (img.status === Image.Ready) {
            img.visible = true;
            other(img).visible = false;
            live = true;
            stale.restart();
            load(other(img));
        } else if (img.status === Image.Error) {
            pending = img;
            retry.restart();
        }
    }

    Timer {
        id: retry
        interval: 1000
        onTriggered: root.load(root.pending)
    }

    Timer {
        id: stale
        interval: 5000
        onTriggered: root.live = false
    }

    Component.onCompleted: load(a)
}
