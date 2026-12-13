# The Windows and Linux apps' own messages, from crates/windows and crates/linux

# Both
host-crashed = Deep Field stopped after an internal error.
host-crashed-restored = Deep Field stopped after an internal error and put your desktop picture back.
# $program is a file path, $error the system's reason
host-couldnt-start = Cannot start {$program}: {$error}
host-couldnt-open = Cannot open {$program}: {$error}
# $error is the system's reason
host-no-log-folder = There is no log folder: {$error}

# Windows
host-windows-wallpaper-missing = Cannot find deepfield-wallpaper.exe in the folder of this program
host-windows-customize-missing = Cannot find the Customize window (deepfield-settings.exe) in the folder of Deep Field. Build it with windows\scripts\dev.ps1, or edit the settings file from the tray menu.
host-windows-no-tray-icon = Cannot make the tray icon: {$error}
host-windows-diagnostics-not-copied = Deep Field cannot copy the diagnostics: {$error}
host-windows-location-off = Location access is off for Deep Field. To turn it on, open Settings > Privacy & security > Location. Then turn on Location services and Let desktop apps access your location.
# $code is a hexadecimal error code
host-windows-location-unreachable = Windows cannot connect to its location service (error {$code}). Check the network, or turn off this setting and set the place manually.
# $why is an error code or the system's reason
host-windows-location-failed = Cannot find the location of this PC ({$why}).
host-windows-no-media-foundation = MP4 video needs the Media Feature Pack, which this edition of Windows does not have. To add it, open Settings > Optional features.
host-windows-export-disk-full = the disk is full. Make space available, or save to a different drive
host-windows-export-access-denied = Windows does not give access to that folder. Select a folder that you can write to
host-windows-export-write-protected = that disk is write-protected
host-windows-export-file-in-use = a different program uses that file. Close that program and try again
host-windows-export-folder-gone = that folder does not exist now
host-windows-export-out-of-memory = Windows does not have sufficient memory to encode the video. Try a smaller phone size
host-windows-export-size-refused = the video encoder of this PC does not accept that size. Try a different phone or a smaller size
host-windows-export-no-encoder = this PC has no MP4 video encoder. Possibly the Media Feature Pack is not installed
host-windows-export-gpu-encoder-failed = the video encoder of the GPU did not start. Update the graphics driver and try again
# $why is the system's reason
host-windows-export-no-hevc = no HEVC encoder ({$why}). Install the HEVC Video Extensions or use h264

# Linux
host-linux-wallpaper-missing = Cannot find deepfield-wallpaper in the folder of this program.
host-linux-customize-missing = Cannot find the Customize window (deepfield-settings) in the folder of Deep Field. Build it with `cargo build --release` in customize, or edit the settings file from the tray menu.
host-linux-no-autostart-folder = HOME is not set, so there is no autostart folder
host-linux-no-save-dialog = there is no Save dialog on this system. Install zenity or kdialog
# $docs is a link to the Linux README
host-linux-no-gpu = Deep Field needs a Vulkan driver. Install the Mesa driver (mesa-vulkan-drivers on Debian, Ubuntu and Fedora, vulkan-radeon or vulkan-intel on Arch) or the NVIDIA proprietary driver. To see what Vulkan finds, run `vulkaninfo --summary`. To try OpenGL, set WGPU_BACKEND=gl. Deep Field does not support OpenGL, and OpenGL can draw incorrectly or slowly. See {$docs}
# $headline says why there's no GPU
host-linux-no-gpu-tray = {$headline} (see the log)
host-linux-no-log-file = Deep Field has no log file for this run.
host-linux-no-ffmpeg = this needs ffmpeg, but Deep Field cannot find it. Install ffmpeg with your package manager
# $encoder is an ffmpeg encoder name such as libx264
host-linux-ffmpeg-no-encoder = this ffmpeg has no {$encoder} encoder. Install a build of ffmpeg that has this encoder
# $error is the connection's reason
host-linux-wayland = cannot connect to an X server ({$error}). The wallpaper needs the Wayland layer-shell protocol or X11, and this desktop has neither
# $error is the compositor's reason (DEEPFIELD_BACKEND=wayland asks for Wayland only)
host-linux-no-layer-shell = cannot show the wallpaper with Wayland: {$error}. The compositor must have the wlr-layer-shell protocol
# $error is the connection's reason
host-linux-compositor-lost = cannot read from the Wayland compositor: {$error}
# the Plasma wallpaper plugin's description in Plasma's wallpaper list
host-linux-plasma-plugin-description = Shows the live Deep Field scene on the desktop.
# the plugin's page in Plasma's wallpaper settings
host-linux-plasma-plugin-settings = Deep Field controls this wallpaper. Open Customize from the Deep Field tray menu to change the scene and its settings.
host-linux-no-x-server = cannot connect to the X server: {$error}
# $why is gsettings' own message
host-linux-lock-screen-not-set = gsettings cannot set the lock screen picture: {$why}
host-linux-no-lock-screen-setting = this desktop has no setting for the lock screen picture ({$why})
# $setting is the setting's value
host-linux-lock-screen-not-local = the lock screen picture is not a local file ({$setting})
host-linux-open-release-page = Open Release Page
