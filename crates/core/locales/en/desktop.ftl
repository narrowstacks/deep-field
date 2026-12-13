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
tray-no-presets = No saved presets
tray-save-preset = Save Current Settings as Preset...
tray-import-preset = Import Preset...
tray-export-preset = Export Current Settings...
tray-schedule = Change on Schedule
tray-set-up-schedule = Set Up Schedule...
tray-skip = Next in Schedule
tray-pixel-size = Pixel Size
# $size is a whole number of pixels
tray-pixels = {$size} px
tray-lock-screen = Show Scene on Lock Screen
tray-guide = Welcome Guide...
tray-edit-settings = Edit Settings File...
tray-troubleshooting = Troubleshooting
tray-show-logs = Show Logs
tray-verbose = Detailed Logs
tray-ignore-occlusion = Draw When Windows Cover the Desktop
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
tooltip-wallpaper-gpu-gave-up = The GPU fails again and again, so the wallpaper is off
tooltip-wallpaper-one-display = A display has no wallpaper
tooltip-wallpaper-no-desktop = The wallpaper cannot get to the desktop
tooltip-gpu-gave-up = The GPU did not start
tooltip-gpu-waiting = Waiting for the GPU
tooltip-software = No usable GPU, so the CPU draws
tooltip-pipe = Commands and Customize cannot connect to Deep Field (Troubleshooting: Show Logs)
tooltip-last-run = Deep Field stopped after an internal error last time (Troubleshooting: Show Logs)
# $parts is one or more of the bug lines below, joined with "; "
tooltip-bugs = {$parts} (Troubleshooting: Show Logs)
tooltip-bug-scene = A bug stopped this scene (select another)
# $what names what stopped, such as "the lock screen still"
tooltip-bug-stopped = A bug stopped {$what}

## Linux's update check (crates/desktop/src/update_check.rs), as notifications
# $latest is the newer version, $current this copy's, $item the tray-update-available line
update-available = Deep Field {$latest} is available
update-available-body = You have version {$current}. Download the new version from its release page, or use the "{$item}" item in the tray menu.
update-available-body-homebrew = You have version {$current}. To install the new version, run "brew upgrade deep-field" in a terminal.
update-up-to-date = Deep Field is up to date
update-up-to-date-body = {$current} is the newest version.
update-failed = Cannot check for updates
update-failed-body = Deep Field cannot connect to GitHub. Check the network connection and try again.

## The lock screen still's status line in the Customize window (crates/desktop/src/lock_screen.rs)
lock-screen-left-alone = Not updated. You selected a different lock screen picture. To replace it, click Set Now.
lock-screen-waiting-gpu = Waiting for the GPU. Deep Field makes the still image when the GPU is available again.
lock-screen-retrying = Cannot make the still image. Deep Field tries again soon.
lock-screen-still-failed = Cannot make the still image. Change the look, or click Set Now to try again.
lock-screen-stopped = Stopped after a bug (Troubleshooting: Show Logs). To try again, restart Deep Field.
# $error is the system's own reason
lock-screen-read-failed = Cannot read the lock screen picture: {$error}
lock-screen-keep-failed = Cannot keep a copy of your lock screen picture: {$error}
lock-screen-make-failed = Cannot make the still image: {$error}
lock-screen-save-kept-failed = Cannot save the copy of your lock screen picture: {$error}
lock-screen-set-failed = Cannot set the lock screen picture: {$error}
# Putting the user's picture back when Deep Field stops: $error is the system's own reason
lock-screen-check-failed = Cannot examine the lock screen picture ({$error}). Deep Field tries again soon.
lock-screen-restore-failed = Cannot put back your lock screen picture ({$error}). Deep Field tries again soon.
lock-screen-set-aside-failed = Cannot move your earlier lock screen picture to a different place ({$error}). Deep Field tries again soon.
lock-screen-original-gone = The original picture is not available. The still image stays.
# $file is where the user's earlier picture is now kept
lock-screen-left-showing = Deep Field did not change the picture. A copy of your earlier picture is in {$file}.
# $time is a time of day in the user's own format
lock-screen-set-at = Set at {$time}.
lock-screen-restored = Your lock screen picture is back.
lock-screen-spotlight-off = If it was a Windows spotlight picture, turn on spotlight again in Settings > Personalization > Lock screen.
# Putting the user's picture back from the uninstaller or the command line
# $file is the record's name, $reason why it doesn't read, $folder where a kept picture is
lock-screen-record-unreadable = Deep Field cannot read {$file} ({$reason}), so the lock screen does not change. Repair or delete {$file}. A copy of your earlier picture is in {$folder}.
lock-screen-nothing-to-restore = Deep Field did not set the lock screen picture, so there is nothing to put back.
lock-screen-not-ours = The lock screen picture is not the still image from Deep Field, so Deep Field did not change it.
