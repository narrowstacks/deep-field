# The Windows and Linux apps' own messages, from crates/windows and crates/linux

# Both
host-crashed = Deep Field stopped after an internal error.
host-crashed-restored = Deep Field stopped after an internal error and put your desktop picture back.
# $program is a file path, $error the system's reason
host-couldnt-start = Couldn't start {$program}: {$error}
host-couldnt-open = Couldn't open {$program}: {$error}
# $error is the system's reason
host-no-log-folder = There's no log folder: {$error}

# Windows
host-windows-wallpaper-missing = deepfield-wallpaper.exe wasn't found next to this program
host-windows-customize-missing = The Customize window (deepfield-settings.exe) wasn't found next to Deep Field. Build it with windows\scripts\dev.ps1, or edit the settings file from the tray menu.
host-windows-no-tray-icon = The tray icon couldn't be made: {$error}
host-windows-diagnostics-not-copied = The diagnostics couldn't be copied: {$error}
host-windows-location-off = Location access is off for Deep Field. Turn it on in Settings > Privacy & security > Location (Location services, and Let desktop apps access your location).
# $code is a hexadecimal error code
host-windows-location-unreachable = Windows couldn't reach its location service (error {$code}). Check the network, or turn this off and set the place by hand.
# $why is an error code or the system's reason
host-windows-location-failed = Couldn't find this PC's location ({$why}).
host-windows-no-media-foundation = MP4 video needs Windows' Media Feature Pack, which this edition of Windows leaves out (add it in Settings, under Optional features)
host-windows-export-disk-full = the disk is full; free some space or save to another drive
host-windows-export-access-denied = Windows denied access to that folder; pick one you can write to
host-windows-export-write-protected = that disk is write-protected
host-windows-export-file-in-use = another program is using that file; close it and try again
host-windows-export-folder-gone = that folder no longer exists
host-windows-export-out-of-memory = Windows ran out of memory encoding the video; try a smaller phone size
host-windows-export-size-refused = this PC's video encoder doesn't accept that size; try another phone or a smaller size
host-windows-export-no-encoder = this PC has no video encoder for MP4; the Media Feature Pack may be missing
host-windows-export-gpu-encoder-failed = the GPU's video encoder failed to start; update the graphics driver and try again
# $why is the system's reason
host-windows-export-no-hevc = no HEVC encoder ({$why}); install the HEVC Video Extensions or use h264

# Linux
host-linux-wallpaper-missing = deepfield-wallpaper wasn't found next to this program.
host-linux-customize-missing = The Customize window (deepfield-settings) wasn't found next to Deep Field. Build it with `cargo build --release` in customize, or edit the settings file from the tray menu.
host-linux-no-autostart-folder = HOME isn't set, so there's no autostart folder
host-linux-no-save-dialog = there's no Save dialog on this system: install zenity or kdialog
# $docs is a link to the Linux README
host-linux-no-gpu = Deep Field needs a Vulkan driver. Install Mesa's (the package mesa-vulkan-drivers on Debian, Ubuntu and Fedora; vulkan-radeon or vulkan-intel on Arch) or the NVIDIA proprietary driver; `vulkaninfo --summary` shows what Vulkan sees. Setting WGPU_BACKEND=gl tries OpenGL instead, which is unsupported and may draw wrongly or slowly. See {$docs}
# $headline says why there's no GPU
host-linux-no-gpu-tray = {$headline} (see the log)
host-linux-no-log-file = Deep Field has no log file this run.
host-linux-no-ffmpeg = this needs ffmpeg, which wasn't found: install it with your package manager
# $encoder is an ffmpeg encoder name such as libx264
host-linux-ffmpeg-no-encoder = this ffmpeg has no {$encoder} encoder; install a build that does
# $error is the connection's reason
host-linux-wayland = couldn't reach an X server ({$error}); this session is Wayland, and the wallpaper needs X11 for now
host-linux-no-x-server = couldn't reach the X server: {$error}
# $why is gsettings' own message
host-linux-lock-screen-not-set = gsettings couldn't set the lock screen picture: {$why}
host-linux-no-lock-screen-setting = this desktop has no lock screen picture setting ({$why})
# $setting is the setting's value
host-linux-lock-screen-not-local = the lock screen picture isn't a local file ({$setting})
host-linux-open-release-page = Open Release Page
