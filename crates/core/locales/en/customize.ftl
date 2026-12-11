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
customize-preview-failed = The preview couldn't start: {$error}
customize-not-on-desktop = Not on your desktop yet. The preview shows how it will look.
customize-set-as-wallpaper = Set as Wallpaper
customize-not-running = Deep Field isn't running, so nothing shows on your desktop.
customize-start = Start
customize-changed-outside = Settings changed outside this window
# $path is the file's place on disk
customize-on-desktop-unsaved = Couldn't save Show on Desktop to {$path}
customize-answer-unreadable = Deep Field gave an answer this window doesn't understand ({$error})
customize-open-failed = Could not open the settings window: {$error}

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
customize-renderer-gave-up = {$reason}. Closing and opening Customize again will try once more.
customize-renderer-restarting = {$reason}. Starting it again.
customize-export-no-renderer = the renderer isn't running ({$reason}), so nothing was written
# $wait is a customize-seconds line
customize-save-failed = Couldn't save the settings: {$error}. Trying again in {$wait}.
customize-close-unsaved = Your latest changes couldn't be saved to {$path}: {$error}.
customize-close-unsaved-stays = The window stays open and keeps trying.
customize-close-unsaved-lost = They were lost when the window closed.
customize-crash = Customize stopped after an internal error.
customize-crash-log = The log, for a bug report, is {$path}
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
    .help = A new order each time round, never showing the same look twice in a row
schedule-transition = Transition
schedule-length = Length
    .help = How long each switch takes
schedule-empty-rotate = Add presets or scenes to rotate through.
schedule-empty-timed = Add presets or scenes and the times they start.
schedule-next-now = Next Now
    .help = Moves on to the next look and starts the interval over
schedule-rotation = Rotation
schedule-rotation-note = Presets bring their whole look; a scene keeps your current settings. Changes you make by hand stay until the next switch.
schedule-times = Times
schedule-times-note = Each one holds until the next starts, overnight too.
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
    .help = Save, apply, import and export your customizations
preset-save-current = Save Current Settings as Preset…
preset-import = Import Preset…
preset-import-prompt = Choose Deep Field preset files to add.
preset-export = Export
preset-export-current = Current Settings…
preset-named-item = {$name}…
preset-rename = Rename
preset-delete = Delete
preset-include-place-menu = Include Live Earth's Place
preset-include-place = Include Live Earth's place
    .help = The latitude and longitude Live Earth is centered on, which can be where you are
preset-name = Preset name
preset-untitled = Untitled
preset-save-title = Save Preset
preset-save-note = Save the current scene and its look under a name. Frame rate and lock screen settings aren't included.
preset-save = Save
preset-replace-title = Replace “{$name}”?
preset-replace-note = A preset with this name already exists. Replacing it can't be undone.
preset-replace = Replace
preset-rename-title = Rename Preset
preset-name-empty = Enter a name for the preset.
preset-name-taken = Another preset already has that name.
preset-delete-title = Delete “{$name}”?
preset-delete-note = Your current settings stay as they are.
preset-export-title = Export “{$name}”
preset-export-note = Anyone with Deep Field can import this file.
preset-save-as = Save As…
preset-applied = Applied “{$name}”
preset-saved = Saved “{$name}”
preset-exported = Exported “{$name}”
# $error is the reason, $files the file names that didn't import
preset-save-failed = Couldn't save the preset: {$error}
preset-rename-failed = Couldn't rename the preset: {$error}
preset-delete-failed = Couldn't delete the preset: {$error}
preset-export-failed = Couldn't export the preset: {$error}
preset-import-failed = Couldn't import {$files}: {$error}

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
phone-look-note = Uses this scene's settings from the other sections. Events are left out.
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
    .help = 1× is the desktop's speed. Faster makes the motion show in a short loop.
phone-save-loop = Save Loop...
    .help = A 3-second MP4 that runs smoothly into itself
phone-export-progress = Export progress
phone-export-note = The loop is 3 seconds that run smoothly into each other, for a video wallpaper or to share. Live Photos need a Mac, which can make one from the same scene.
phone-mp4-video = MP4 video
phone-png-image = PNG image
phone-choosing = Choosing where to save...
phone-rendering-loop = Rendering the loop...
phone-rendering-still = Rendering the still...
# $file is the saved file's name; $error why it couldn't be saved
phone-saved = Saved {$file}.
phone-save-failed = Couldn't save it: {$error}
phone-renderer-stopped = the renderer has stopped.
phone-dialog-closed = the dialog closed without an answer

## The welcome guide. $scene is the scene's name.
welcome-title = Welcome to Deep Field
welcome-intro = Deep Field puts a moving space scene behind your windows: black holes, galaxies, auroras, ringed planets and more, drawn as dithered pixel art.
welcome-intro-on-desktop = Take a minute to pick a scene and try a few looks. Changes show on your desktop as you make them.
welcome-intro-not-on-desktop = Your desktop stays as it is for now. Take a minute to pick a scene and try a few looks, and set it as your wallpaper at the end if you like it.
welcome-afterwards = Afterwards, Deep Field lives in the notification area, by the clock.
welcome-preview-caption = Live preview of {$scene}, as it will look on your desktop
welcome-pick = Pick a scene
welcome-looks = Try a few looks
welcome-looks-note = Click to turn each one on or off and watch the preview. There are many more settings in Customize.
welcome-undo-all = Undo All
welcome-ready = Ready when you are
welcome-ready-on-desktop = {$scene} is on every display. You can change anything later from the tray icon, under Customize.
welcome-ready-not-on-desktop = Set as Wallpaper puts {$scene} on every display. You can change anything later from the tray icon, under Customize.
welcome-login = Start Deep Field when you sign in
welcome-lock-screen = Show a still of this scene on the lock screen
    .help = The lock screen can't animate, so it shows a still. Your own picture comes back if you turn this off.
welcome-not-now = Not Now
    .help = Close the guide without changing your desktop. Turn it on later in Customize or from the tray icon.
welcome-back = Back
welcome-done = Done
welcome-get-started = Get Started
welcome-continue = Continue
# $step counts from 1 to $steps
welcome-step = Step {$step} of {$steps}
# $error is the system's reason
welcome-login-failed = Couldn't change the startup setting: {$error}

## The Scene, Sky, Image and System sections
customize-reset = Reset
# $scene is the scene's name, spoken with the Reset button
customize-reset-scene = Reset {$scene}
customize-reset-scene-help = Puts this scene's settings and colors back to their defaults
# $note says which settings the scene shares with another
customize-reset-scene-help-shared = Puts this scene's settings and colors back to their defaults. {$note}
customize-colors = Colors
customize-planets = Planets
customize-planets-note = Around the black hole and wormhole, planets bend as they pass behind. Rings show only in those two scenes.
customize-camera = Camera
customize-star = Star
customize-star-a = Star A
customize-star-b = Star B
customize-inner-star-a = Inner star A
customize-inner-star-b = Inner star B
customize-outer-star = Outer star
customize-gaps = Gaps: {$count}
    .help = Each gap is cleared by a forming planet orbiting inside it
customize-custom = Custom
customize-detection = Detection
    .help = Load the masses, spins and viewing angle of a merger LIGO, Virgo and KAGRA heard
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
    .help = Ask Windows for this PC's location again
    .label = Update location
customize-location-updating = Updating...
customize-location-not-running = Deep Field isn't running; it finds this PC's location once it starts.
customize-location-note = This place stays in the middle of Earth's disk, with north up.
customize-freeze-time = Freeze time
customize-place = Place
customize-time = Time
customize-live-data = Live data
customize-live-data-note = Clouds from geostationary weather satellites; aurora from NOAA's OVATION forecast.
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
customize-merger-cycle-note = The merger ends every cycle; set how often with Cycle length.
customize-eclipse-cycle-note = Eruptions wait for totality, when the corona is out.
customize-eclipse-held-note = Held at totality, eruptions come every few minutes, with small jets in between.
customize-real-sky-note = {$scene} draws the real sky, so the shared sky settings and events don't apply to it. Its own Stars and Milky Way are under Scene.
customize-background = Background
customize-randomize = Randomize
customize-original = Original
customize-star-field-original = Star field: original
# $seed is a number that picks the star field
customize-star-field = Star field: {$seed}
customize-supernovae = Supernovae
customize-comets = Comets
customize-sky-events-note = At Normal, a supernova goes off about every 6 minutes and a comet passes about every 9. Each plays out over two to three minutes.
customize-separate = Separate settings for {$scene}
    .help = Give this scene its own tone, glow and pixel look. Turning it off goes back to the shared settings.
customize-separate-on = These settings apply only to {$scene}. Other scenes keep the shared ones.
customize-separate-off = These settings are shared by every scene that doesn't have its own.
customize-tone = Tone
customize-reset-image = Reset tone and glow
    .help = Puts tone and glow back to their defaults
customize-tone-note = Applied before the dither, so the result stays pixel-dithered.
customize-glow = Glow
customize-glow-note = Adds a glow around bright light. Off uses no extra power.
customize-levels = Color levels per channel
customize-pixels = Pixels
customize-fps = {$fps} fps
customize-frame-rate = Frame rate
customize-performance = Performance
customize-performance-note = Rendering pauses while a full-screen app has the focus. With battery saver on it drops to 12 fps. Higher rates use more power.
customize-desktop = Desktop
customize-desktop-note = Off puts your own desktop picture back. The tray icon's menu has this switch too.
customize-startup = Startup
customize-startup-note = Adds Deep Field to the apps Windows starts when you sign in (Settings > Apps > Startup lists it too).
customize-settings-file = Settings file
customize-open-folder = Open Folder
customize-edit-file = Edit File
# $path is where the settings file is
customize-settings-file-note = {$path}. The wallpaper picks up changes to it within a second, and so does this window.
customize-reset-all = Reset All Settings...
customize-reset-all-confirm = Click Again to Reset Everything
customize-reset-all-done = Every setting is back to its default
customize-reduce-motion = Reduce motion
customize-reduce-motion-picker = When Reduce Motion is on
customize-reduce-motion-off = It's off now, so the wallpaper moves as usual.
customize-reduce-motion-calm = It's on now, so the wallpaper is calmed.
customize-reduce-motion-still = It's on now, so the wallpaper holds a still.
customize-reduce-motion-ignore = It's on now, and the wallpaper moves as usual.
# $setting is where the system's own switch is
customize-reduce-motion-note = The system asks apps to reduce motion with {$setting}. Calm slows the scene to a quarter speed, turns off flashes such as supernovae, flares and lightning, and twinkles, and schedule changes dissolve.
customize-lock-screen-title = Lock screen
customize-lock-screen = Use a still of this scene for the lock screen
customize-lock-screen-rendering = Rendering...
customize-lock-screen-not-running = Deep Field isn't running; the still is set once it starts.
customize-lock-screen-set-now = Set Now
    .help = Render the still and set it, replacing a picture you chose since
customize-lock-screen-note = The lock screen shows a picture, not the animation. Turning this off, or uninstalling, puts your own picture back; Windows spotlight comes back as a fixed picture, so turn it on again in Settings > Personalization > Lock screen.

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

