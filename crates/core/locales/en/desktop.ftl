### Deep Field's tray menu and the messages the Windows and Linux apps show outside the Customize
### window, in English: the source text every other language translates. How the ids work and how
### to add a language: docs/LOCALIZATION.md.

## The tray menu (crates/desktop/src/tray_menu.rs). A trailing "..." means the item opens a window.
tray-show-on-desktop = Show on Desktop
tray-pause = Pause Animation
tray-resume = Resume Animation
tray-customize = Customize...
tray-scene = Scene
tray-presets = Presets
tray-no-presets = No saved presets yet
tray-save-preset = Save Current Settings as Preset...
tray-import-preset = Import Preset...
tray-export-preset = Export Current Settings...
tray-schedule = Change on Schedule
tray-set-up-schedule = Set Up Schedule...
tray-skip = Next in Schedule
tray-pixel-size = Pixel Size
# $size is a whole number of pixels
tray-pixels = {$size} px
tray-lock-screen = Use Scene on Lock Screen
tray-guide = Welcome Guide...
tray-edit-settings = Edit Settings File...
tray-troubleshooting = Troubleshooting
tray-show-logs = Show Logs
tray-verbose = Verbose Logging
tray-ignore-occlusion = Draw Under Covering Windows
tray-copy-diagnostics = Copy Diagnostics
tray-check-for-updates = Check for Updates...
tray-auto-update-check = Check for Updates Automatically
# Linux, once a check has found a newer $version
tray-update-available = Version {$version} is available...
tray-quit = Quit Deep Field

## The tray icon's tooltip: the app's name, then each problem, joined with "; ". Windows cuts it
## at 127 characters, so keep the notes short.
tooltip-app = Deep Field
tooltip-with-problems = Deep Field: {$problems}
# where a wallpaper problem's note points; $what is one of the tooltip-wallpaper or -gpu lines
tooltip-see-logs-and-diagnostics = {$what} (Troubleshooting: Show Logs, Copy Diagnostics)
tooltip-wallpaper-gpu-gave-up = The GPU keeps failing, wallpaper off
tooltip-wallpaper-one-display = A display has no wallpaper
tooltip-wallpaper-no-desktop = The wallpaper can't reach the desktop
tooltip-gpu-gave-up = The GPU didn't start
tooltip-gpu-waiting = Waiting for the GPU
tooltip-software = No usable graphics card; drawing in software
tooltip-pipe = Commands and Customize can't reach it (Troubleshooting: Show Logs)
tooltip-last-run = Deep Field crashed last time (Troubleshooting: Show Logs)
# $parts is one or more of the bug lines below, joined with "; "
tooltip-bugs = {$parts} (Troubleshooting: Show Logs)
tooltip-bug-scene = A bug stopped this scene; pick another
# $what names what stopped, such as "the lock screen still"
tooltip-bug-stopped = A bug stopped {$what}

## Linux's update check (crates/desktop/src/update_check.rs), as notifications
# $latest is the newer version, $current this copy's, $item the tray-update-available line
update-available = Deep Field {$latest} is available
update-available-body = You have {$current}. Download the new version from its release page, or from the tray menu's "{$item}" item.
update-up-to-date = Deep Field is up to date
update-up-to-date-body = {$current} is the newest version.
update-failed = Couldn't check for updates
update-failed-body = Deep Field couldn't reach GitHub. Check the connection and try again.

## The lock screen still's status line in the Customize window (crates/desktop/src/lock_screen.rs)
lock-screen-left-alone = Not updated: you chose another lock screen picture. Use Set Now to replace it.
lock-screen-waiting-gpu = Waiting for the graphics card; the still is made once it's back.
lock-screen-retrying = Couldn't make the still; trying again shortly.
lock-screen-still-failed = Couldn't make the still. Change the look or use Set Now to try again.
lock-screen-stopped = Stopped after a bug (Troubleshooting: Show Logs). Restart Deep Field to try again.
# $error is the system's own reason
lock-screen-read-failed = Couldn't read the lock screen picture: {$error}
lock-screen-keep-failed = Couldn't keep a copy of your lock screen picture: {$error}
lock-screen-make-failed = Couldn't make the still: {$error}
lock-screen-save-kept-failed = Couldn't save what was kept of your lock screen picture: {$error}
lock-screen-set-failed = Couldn't set the lock screen picture: {$error}
# $time is a time of day in the user's own format
lock-screen-set-at = Set at {$time}.
lock-screen-restored = Restored your lock screen picture.
lock-screen-spotlight-off = If it was a Windows spotlight picture, turn spotlight on again in Settings > Personalization > Lock screen.
# Putting the user's picture back from the uninstaller or the command line
# $file is the record's name, $reason why it doesn't read, $folder where a kept picture is
lock-screen-record-unreadable = {$file} doesn't read ({$reason}), so the lock screen is left alone. Fix or delete it; a picture kept from before is in {$folder}.
lock-screen-nothing-to-restore = Deep Field hasn't set the lock screen picture; nothing to put back.
lock-screen-not-ours = Left the lock screen picture showing: it isn't Deep Field's still.
