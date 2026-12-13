// The plugin's page in Plasma's wallpaper settings: Deep Field's own settings are in Customize.
// plasma.rs fills in the text from crates/core/locales/en/ when it installs the package.

import QtQuick
import QtQuick.Controls as QQC2
import QtQuick.Layouts
import org.kde.kirigami as Kirigami

ColumnLayout {
    id: root

    // Plasma sets these on every wallpaper page; this page has nothing of its own to save
    property var configDialog
    property var wallpaperConfiguration: ({})
    property string cfg_Token
    property int cfg_Port
    property string cfg_Fallback

    QQC2.Label {
        Layout.fillWidth: true
        wrapMode: Text.Wrap
        text: "{CONFIG_NOTE}"
    }

    Item {
        Layout.fillHeight: true
    }
}
