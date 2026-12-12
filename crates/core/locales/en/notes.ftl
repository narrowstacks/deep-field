## The Schedule section's line on what's showing and what's next
schedule-status-off = Off. Your wallpaper does not change.
schedule-status-empty = There is nothing to show yet.
schedule-status-not-started = Nothing has started yet.
schedule-status-focus = A Focus filter selects the wallpaper now. The schedule starts again when the Focus filter stops.
schedule-status-removed = You removed the scheduled look before it showed.
schedule-status-by-hand = You changed the look after the last switch.
schedule-status-preset-deleted = You deleted the scheduled preset, so the wallpaper does not change.
# $name is the scene or preset showing
schedule-status-now = Now: {$name}.
schedule-status-now-removed = Now: {$name} (not in the schedule now).
# $time is when, as schedule-tomorrow or schedule-date-time say it, or a bare time of day today
schedule-status-next = Next switch: {$time}.
# $time is a time of day in the system's format; $date a date
schedule-tomorrow = Tomorrow, {$time}
schedule-date-time = {$date}, {$time}

## Why a Show Me button's event can't show right now
sky-hidden-comet-no-room = There is no open sky for a comet with these settings
sky-hidden-supernova-no-room = There is no open sky for a supernova with these settings
sky-hidden-comet-too-bright = The sky is too bright for a comet now
sky-hidden-supernova-too-bright = The sky is too bright for a supernova now

## Saved presets and schedule that do not read or save. $file is the file's name as a person
## reads it, $reason and $error the system's own words, $count a number of entries.
saved-presets-invalid = Deep Field cannot read {$file} ({$reason}). When you change a preset next, Deep Field keeps a copy of the file and replaces it.
saved-presets-blocked = Deep Field cannot read {$file} ({$reason}). Deep Field does not save presets until it can read the file.
saved-presets-unread = { $count ->
    [one] This version of Deep Field cannot read 1 preset in {$file}. The preset stays as it is.
   *[other] This version of Deep Field cannot read {$count} presets in {$file}. The presets stay as they are.
}
saved-presets-save-failed = Cannot save {$file}: {$error}
# $name is the preset's name
saved-presets-unread-named = A saved preset has the name “{$name}”, but this version of Deep Field cannot read it. Deep Field does not replace that preset.
saved-schedule-save-failed = Cannot save the schedule: {$error}
saved-schedule-blocked = Deep Field cannot read schedule.json ({$reason}). Deep Field does not save over the file until it can read it.
saved-schedule-invalid = schedule.json is not valid ({$reason}). At the next change, Deep Field first keeps a copy of the file.
saved-schedule-kept-copy = A copy of the schedule that Deep Field could not read is in {$file}.
saved-schedule-unread = { $count ->
    [one] This version of Deep Field cannot read 1 entry in schedule.json. The entry stays as it is.
   *[other] This version of Deep Field cannot read {$count} entries in schedule.json. The entries stay as they are.
}
