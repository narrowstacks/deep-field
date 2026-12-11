import AppKit
import DeepFieldKit

/// The app's menu bar menus: the app menu, Edit and Window. They show only while Deep Field
/// is in the Dock (Customize open with "Show in Dock" on), but they're installed from launch so
/// their key equivalents (copy and paste in text fields, Close, Minimize) work in every window.
enum MainMenu {
    static func build(target: AppDelegate) -> NSMenu {
        let main = NSMenu()
        let name = "Deep Field"

        let app = NSMenu(title: name)
        app.addItem(item(tr("mac-menu-about", ["app": name]), #selector(AppDelegate.showAbout), target: target))
        if Updater.isAvailable {
            app.addItem(item(tr("mac-app-delegate-check-for-updates"), #selector(AppDelegate.checkForUpdates), target: target))
        }
        app.addItem(.separator())
        app.addItem(item(tr("mac-app-delegate-customize"), #selector(AppDelegate.showCustomize), ",", target: target))
        app.addItem(.separator())
        let services = NSMenu(title: tr("mac-main-menu-services"))
        let servicesItem = NSMenuItem(title: tr("mac-main-menu-services"), action: nil, keyEquivalent: "")
        servicesItem.submenu = services
        NSApp.servicesMenu = services
        app.addItem(servicesItem)
        app.addItem(.separator())
        app.addItem(item(tr("mac-menu-hide", ["app": name]), #selector(NSApplication.hide(_:)), "h"))
        let others = item(tr("mac-main-menu-hide-others"), #selector(NSApplication.hideOtherApplications(_:)), "h")
        others.keyEquivalentModifierMask = [.command, .option]
        app.addItem(others)
        app.addItem(item(tr("mac-main-menu-show-all"), #selector(NSApplication.unhideAllApplications(_:))))
        app.addItem(.separator())
        app.addItem(item(tr("mac-menu-quit", ["app": name]), #selector(NSApplication.terminate(_:)), "q"))
        add(app, to: main)

        let edit = NSMenu(title: tr("mac-main-menu-edit"))
        edit.addItem(item(tr("mac-main-menu-undo"), Selector(("undo:")), "z"))
        let redo = item(tr("mac-main-menu-redo"), Selector(("redo:")), "z")
        redo.keyEquivalentModifierMask = [.command, .shift]
        edit.addItem(redo)
        edit.addItem(.separator())
        edit.addItem(item(tr("mac-main-menu-cut"), #selector(NSText.cut(_:)), "x"))
        edit.addItem(item(tr("mac-main-menu-copy"), #selector(NSText.copy(_:)), "c"))
        edit.addItem(item(tr("mac-main-menu-paste"), #selector(NSText.paste(_:)), "v"))
        edit.addItem(item(tr("mac-main-menu-select-all"), #selector(NSText.selectAll(_:)), "a"))
        add(edit, to: main)

        let window = NSMenu(title: tr("mac-main-menu-window"))
        window.addItem(item(tr("mac-main-menu-minimize"), #selector(NSWindow.performMiniaturize(_:)), "m"))
        window.addItem(item(tr("mac-main-menu-zoom"), #selector(NSWindow.performZoom(_:))))
        window.addItem(item(tr("mac-main-menu-close"), #selector(NSWindow.performClose(_:)), "w"))
        window.addItem(.separator())
        window.addItem(item(tr("mac-main-menu-bring-all-to-front"), #selector(NSApplication.arrangeInFront(_:))))
        NSApp.windowsMenu = window
        add(window, to: main)
        return main
    }

    private static func item(_ title: String, _ action: Selector, _ key: String = "", target: AnyObject? = nil) -> NSMenuItem {
        let item = NSMenuItem(title: title, action: action, keyEquivalent: key)
        item.target = target
        return item
    }

    private static func add(_ menu: NSMenu, to main: NSMenu) {
        let item = NSMenuItem(title: menu.title, action: nil, keyEquivalent: "")
        item.submenu = menu
        main.addItem(item)
    }
}
