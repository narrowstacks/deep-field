### The Windows and Linux Customize window's own words (its sections, groups, buttons, notes and
### messages), in English: the source text every other language translates. The labels of the
### settings themselves are in controls.ftl and sliders.ftl. How the ids work and how to add a
### language: docs/LOCALIZATION.md.

## The window around the sections
section-scene = Scene
section-sky = Sky
section-image = Image
section-system = System
section-phone = Phone
section-schedule = Schedule
customize-section = Section
customize-scenes = Scenes
# $scene is the scene's name
customize-preview-label = Live preview of {$scene}
customize-preview-scale = Preview scale
customize-preview-fit = Fit
customize-preview-actual = 1:1
# $error is the system's own reason, here and below
customize-preview-failed = The preview cannot start: {$error}
customize-not-on-desktop = Not on your desktop yet. The preview shows the result.
customize-set-as-wallpaper = Set as Wallpaper
customize-not-running = Deep Field is not running, so nothing shows on your desktop.
customize-start = Start
customize-changed-outside = Settings changed outside this window
# $path is the file's place on disk
customize-on-desktop-unsaved = Cannot save Show on Desktop to {$path}
customize-answer-unreadable = Deep Field sent an answer that this window cannot read ({$error})
customize-open-failed = Cannot open the settings window: {$error}

## Controls. $noun names what a stepper counts ("gaps"); $name a color preset.
customize-decrease = Decrease {$noun}
customize-increase = Increase {$noun}
customize-swatch-label = {$name} colors
customize-color-presets = Color presets
customize-moment = Moment
customize-now = Now
    .label = Set Moment to Now
## The buttons that start an event now. $title is the event's or setting's name as shown;
## $name the event's name in sentence case.
customize-show-me = Show Me
customize-show-me-heading = Show me
customize-show-me-named = {$title}, Show Me
customize-show-me-for = Show Me, {$title}
customize-demo-started = {$name} started

## When something goes wrong behind the window. $reason and $error are the system's own words.
customize-renderer-gave-up = {$reason}. To try again, close Customize and open it again.
customize-renderer-restarting = {$reason}. Starting the renderer again.
customize-export-no-renderer = the renderer is not running ({$reason}), so Deep Field wrote no file
# $wait is a customize-seconds line
customize-save-failed = Cannot save the settings: {$error}. Deep Field tries again in {$wait}.
customize-close-unsaved = Cannot save your latest changes to {$path}: {$error}.
customize-close-unsaved-stays = The window stays open and continues to try.
customize-close-unsaved-lost = The changes are lost because the window closed.
customize-crash = Customize stopped after an internal error.
customize-crash-log = The log for a bug report is {$path}
customize-seconds = { $count ->
    [one] 1 second
   *[other] {$count} seconds
}
customize-reduce-motion-windows = Animation effects off (Settings > Accessibility > Visual effects)
customize-reduce-motion-gnome = Reduce Animation on (GNOME's Settings > Accessibility)

## The Schedule section. Its section title is section-schedule; menu titles shared with the tray
## (tray-presets, tray-no-presets) are in desktop.ftl.
schedule-enabled = Change the wallpaper on a schedule
schedule-type = Schedule type
schedule-every = Every
schedule-shuffle = Shuffle
    .help = A new order for each cycle. The same look never shows two times in sequence.
schedule-transition = Transition
schedule-length = Length
    .help = The time of each switch
schedule-empty-rotate = Add presets or scenes to the rotation.
schedule-empty-timed = Add presets or scenes, and the times when they start.
schedule-next-now = Next Now
    .help = Goes to the next look and starts the interval again
schedule-rotation = Rotation
schedule-rotation-note = A preset changes all of the look. A scene keeps your current settings. Changes that you make manually stay until the next switch.
schedule-times = Times
schedule-times-note = Each entry stays until the next entry starts, also overnight.
schedule-add = Add
schedule-deleted-preset = Deleted preset
schedule-move-up = Move Up
schedule-remove = Remove
# $number counts the entries from 1; $day is a weekday's full name
schedule-entry-starts = Entry {$number} starts
schedule-entry-shows = Entry {$number} shows
schedule-entry-options = Entry {$number} options
schedule-entry-day = {$day}, entry {$number}

## Presets: the menu and its dialogs. $name is a preset's name; quotes go round it as shown.
preset-menu =
    .help = Save, apply, import and export your settings
preset-save-current = Save Current Settings as Preset…
preset-import = Import Preset…
preset-import-prompt = Select the Deep Field preset files to add.
preset-export = Export
preset-export-current = Current Settings…
preset-named-item = {$name}…
preset-rename = Rename
preset-delete = Delete
preset-include-place-menu = Include Live Earth's Place
preset-include-place = Include Live Earth's place
    .help = The latitude and longitude at the center of Live Earth. This can be your location.
preset-name = Preset name
preset-untitled = Untitled
preset-save-title = Save Preset
preset-save-note = Save the current scene and its look with a name. Presets do not include the frame rate and lock screen settings.
preset-save = Save
preset-replace-title = Replace “{$name}”?
preset-replace-note = A preset with this name exists. If you replace this preset, you cannot undo the change.
preset-replace = Replace
preset-rename-title = Rename Preset
preset-name-empty = Enter a name for the preset.
preset-name-taken = A different preset has that name.
preset-delete-title = Delete “{$name}”?
preset-delete-note = Your current settings do not change.
preset-export-title = Export “{$name}”
preset-export-note = Anyone with Deep Field can import this file.
preset-save-as = Save As…
preset-applied = Applied “{$name}”
preset-saved = Saved “{$name}”
preset-exported = Exported “{$name}”
preset-added = Added “{$name}”
# The name of the file type in Open and Save dialogs, and in the file manager
preset-file-type = Deep Field preset
# The dialog that shows a preset from a file before it is added. $scene is a scene's name.
preset-open-title = Preset “{$name}”
preset-open-scene = Scene: {$scene}
preset-open-place = This preset includes a place for Live Earth.
preset-open-note = If you select Apply, Deep Field adds this preset and shows its look on the desktop. Add to Presets does not change your current look.
preset-open-apply = Apply
preset-open-add = Add to Presets
preset-preview-label = Still image of the preset “{$name}”
# $error is the reason, $files the file names that didn't import
preset-save-failed = Cannot save the preset: {$error}
preset-rename-failed = Cannot rename the preset: {$error}
preset-delete-failed = Cannot delete the preset: {$error}
preset-export-failed = Cannot export the preset: {$error}
preset-import-failed = Cannot import {$files}: {$error}

## The Phone section. $width and $height are whole pixels.
phone-preview-label = Phone preview of {$scene}
phone-size = {$width} × {$height}
phone-size-smooth = {$width} × {$height}, smooth
phone-size-spoken = Size in pixels, {$width} by {$height}
phone-iphone = iPhone
phone-model = Model
phone-custom-size = Custom size
phone-size-in-pixels = Size in pixels
phone-width = Width in pixels
phone-height = Height in pixels
phone-look = Look
phone-look-note = The phone image uses the settings of this scene from the other sections, without events.
phone-style = Style
phone-dithered = Dithered
phone-smooth = Smooth
phone-pixel-size = Pixel size
# $size is the pixel size the export picks by itself
phone-pixel-auto = Auto ({$size} px)
phone-clock = Show the Lock Screen clock
phone-reset-framing = Reset Framing
phone-still = Still (PNG)
phone-save-still = Save Still...
phone-loop = Loop (MP4)
phone-loop-motion = Loop motion
    .help = 1× is the speed on the desktop. At a higher speed, more motion shows in a short loop.
phone-save-loop = Save Loop...
    .help = A 3-second MP4 that loops smoothly
phone-export-progress = Export progress
phone-export-note = The loop is 3 seconds long, and its end joins smoothly to its start. Use it as a video wallpaper or share it. To make a Live Photo of the same scene, use a Mac.
phone-mp4-video = MP4 video
phone-png-image = PNG image
phone-choosing = Selecting where to save...
phone-rendering-loop = Making the loop...
phone-rendering-still = Making the still image...
# $file is the saved file's name; $error why it couldn't be saved
phone-saved = Saved {$file}.
phone-save-failed = Cannot save the file: {$error}
phone-renderer-stopped = the renderer stopped.
phone-dialog-closed = the dialog closed without an answer

## The welcome guide. $scene is the scene's name.
welcome-title = Welcome to Deep Field
welcome-intro = Deep Field shows a moving space scene behind your windows. It has black holes, galaxies, auroras, ringed planets and more, drawn as dithered pixel art.
welcome-intro-on-desktop = Select a scene and try some looks. Your desktop shows each change immediately.
welcome-intro-not-on-desktop = Your desktop does not change for now. Select a scene and try some looks. At the end, you can set the scene as your wallpaper.
welcome-afterwards = After this guide, Deep Field is in the notification area, near the clock.
welcome-preview-caption = Live preview of {$scene}, as it looks on your desktop
welcome-pick = Select a scene
welcome-looks = Try some looks
welcome-looks-note = Click each look to turn it on or off, and watch the preview. Customize has many more settings.
welcome-undo-all = Undo All
welcome-ready = Ready
welcome-ready-on-desktop = {$scene} is on all displays. To change settings later, open Customize from the tray icon.
welcome-ready-not-on-desktop = Set as Wallpaper puts {$scene} on all displays. To change settings later, open Customize from the tray icon.
welcome-login = Start Deep Field when you sign in
welcome-lock-screen = Show this scene on the lock screen
    .help = The lock screen cannot show motion, so it shows a still image. If you turn this off, your own picture comes back.
welcome-not-now = Not Now
    .help = Close the guide and do not change your desktop. To turn it on later, use Customize or the tray icon.
welcome-back = Back
welcome-done = Done
welcome-get-started = Get Started
welcome-continue = Continue
# $step counts from 1 to $steps
welcome-step = Step {$step} of {$steps}
# $error is the system's reason
welcome-login-failed = Cannot change the startup setting: {$error}

## The Scene, Sky, Image and System sections
customize-reset = Reset
# $scene is the scene's name, spoken with the Reset button
customize-reset-scene = Reset {$scene}
customize-reset-scene-help = Sets the settings and colors of this scene back to their defaults
# $note says which settings the scene shares with another
customize-reset-scene-help-shared = Sets the settings and colors of this scene back to their defaults. {$note}
customize-colors = Colors
customize-planets = Planets
customize-planets-note = Around the black hole and the wormhole, planets look bent when they go behind. Rings show only in these two scenes.
customize-camera = Camera
customize-star = Star
customize-star-a = Star A
customize-star-b = Star B
customize-inner-star-a = Inner star A
customize-inner-star-b = Inner star B
customize-outer-star = Outer star
customize-gaps = Gaps: {$count}
    .help = A new planet in orbit inside each gap clears the gap
customize-custom = Custom
customize-detection = Detection
    .help = Load the masses, spins and viewing angle of a merger that LIGO, Virgo and KAGRA detected
customize-dyson-rings = Rings: {$count}
customize-spiral-arms = Spiral arms: {$count}
customize-moons-count = Moons: {$count}
customize-planet-count = Planets: {$count}
customize-rings = Rings
customize-lighting = Lighting
customize-moons = Moons
customize-earth = Earth
customize-view = View
customize-location = Location
customize-location-update = Update
    .help = Ask Windows for the location of this PC again
    .label = Update location
customize-location-updating = Updating...
customize-location-not-running = Deep Field is not running. Deep Field finds the location of this PC when it starts.
customize-location-note = This place stays at the center of the disk of Earth, with north at the top.
customize-freeze-time = Freeze time
customize-place = Place
customize-time = Time
customize-live-data = Live data
customize-live-data-note = Clouds come from geostationary weather satellites. Aurora comes from the NOAA OVATION forecast.
customize-night-side = Night side
customize-composition = Composition
customize-ground = Ground
customize-in-the-sky = In the sky
customize-air = Air
customize-framing = Framing
customize-framing-whole-star = Whole Star
customize-framing-limb = Limb
customize-framing-close-up = Close-Up
customize-arrangement = Arrangement
customize-shuffle = Shuffle
customize-events = Events
customize-merger-cycle-note = Each cycle ends with the merger. To set how often, use Cycle length.
customize-eclipse-cycle-note = Eruptions occur only at totality, when the corona shows.
customize-eclipse-held-note = At totality, eruptions occur every few minutes, with small jets between them.
customize-real-sky-note = {$scene} shows the real sky. The shared sky settings and events do not change this scene. To change its stars and Milky Way, go to the Scene tab.
customize-background = Background
customize-randomize = Randomize
customize-original = Original
customize-star-field-original = Star field: original
# $seed is a number that picks the star field
customize-star-field = Star field: {$seed}
customize-supernovae = Supernovae
customize-comets = Comets
customize-sky-events-note = At Normal, a supernova occurs approximately every 6 minutes and a comet approximately every 9 minutes. Each event continues for two to three minutes.
customize-separate = Separate settings for {$scene}
    .help = Give this scene its own tone, glow and pixel look. If you turn this off, the scene uses the shared settings again.
customize-separate-on = These settings apply only to {$scene}. Other scenes keep the shared settings.
customize-separate-off = All scenes without their own settings use these shared settings.
customize-tone = Tone
customize-reset-image = Reset tone and glow
    .help = Sets tone and glow back to their defaults
customize-tone-note = Deep Field applies tone before the dither, so the result stays pixel-dithered.
customize-glow = Glow
customize-glow-note = Adds a glow around bright light. Glow uses power only when it is on.
customize-levels = Color levels per channel
customize-pixels = Pixels
customize-fps = {$fps} fps
customize-frame-rate = Frame rate
customize-performance = Performance
customize-performance-note = Rendering stops when windows cover a display. When the computer uses battery power or the power-saver profile is on, the frame rate decreases to 12 fps. Higher rates use more power.
customize-performance-note-windows = Rendering stops when windows cover a display. When windows cover half of a display or more, the frame rate on that display decreases. When the computer uses battery power or battery saver is on, the frame rate decreases to 12 fps. Higher rates use more power.
customize-desktop = Desktop
customize-desktop-note = If you turn this off, your own desktop picture comes back. The tray menu also has this switch.
customize-startup = Startup
customize-startup-note = Adds Deep Field to the apps that Windows starts when you sign in. Settings > Apps > Startup also shows Deep Field.
customize-settings-file = Settings file
customize-open-folder = Open Folder
customize-edit-file = Edit File
# $path is where the settings file is
customize-settings-file-note = {$path}. The wallpaper and this window read changes to this file in less than one second.
customize-reset-all = Reset All Settings...
customize-reset-all-confirm = Click Again to Reset Everything
customize-reset-all-done = All settings are back to their defaults
customize-reduce-motion = Reduce motion
customize-reduce-motion-picker = When Reduce Motion is on
customize-reduce-motion-off = Reduce Motion is off now, so the wallpaper moves as usual.
customize-reduce-motion-calm = Reduce Motion is on now, so the wallpaper is calm.
customize-reduce-motion-still = Reduce Motion is on now, so the wallpaper shows a still image.
customize-reduce-motion-ignore = Reduce Motion is on now, but the wallpaper moves as usual.
# $setting is where the system's own switch is
customize-reduce-motion-note = With {$setting}, the system tells apps to reduce motion. Calm makes the scene 4 times slower and stops flashes such as supernovae, flares, lightning and twinkles. Schedule changes use a dissolve.
customize-lock-screen-title = Lock screen
customize-lock-screen = Show this scene on the lock screen
customize-lock-screen-rendering = Working...
customize-lock-screen-not-running = Deep Field is not running. Deep Field sets the still image when it starts.
customize-lock-screen-set-now = Set Now
    .help = Make the still image and set it. This replaces a picture that you selected after the last update.
customize-lock-screen-note = The lock screen shows a picture, not the animation. If you turn this off or uninstall Deep Field, your own picture comes back. Windows spotlight comes back as a fixed picture. To turn on spotlight again, open Settings > Personalization > Lock screen.

## Names of events on Show Me buttons
event-outburst = Outburst
event-tail-disconnection = Tail Disconnection
event-flare = Flare
event-surge = Surge
event-prominence-eruption = Prominence Eruption
event-coronal-mass-ejection = Coronal Mass Ejection
event-comet-impact = Comet Impact
event-merger = Merger
event-reorientation-wave = Reorientation Wave
event-star-glint = Star Glint
event-eruption = Eruption
event-substorm = Substorm
event-white-storm = White Storm
event-shell-ejection = Shell Ejection
event-infall = Infall
event-emergence = Emergence
event-rim-flare = Rim Flare
event-far-side-supernova = Far-Side Supernova
event-supernova = Supernova
event-comet = Comet

customize-cancel = Cancel

## Weekdays, for when the system doesn't name them. .short is the day button's letter.
day-sunday = Sunday
    .short = S
day-monday = Monday
    .short = M
day-tuesday = Tuesday
    .short = T
day-wednesday = Wednesday
    .short = W
day-thursday = Thursday
    .short = T
day-friday = Friday
    .short = F
day-saturday = Saturday
    .short = S

