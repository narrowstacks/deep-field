// The C interface to deepfield-core (crates/ffi/src/lib.rs), for the Mac app. Written by hand: the
// surface is small, and data crosses it as JSON in the saved config's format, so it stays the
// contract it already is between the apps. A test (crates/ffi/src/header_check.rs) checks every
// declaration against the Rust export: names, argument names, types and struct fields.
//
// Strings passed in are UTF-8 and borrowed for the call. A string returned is the caller's, freed
// with df_string_free; NULL means the input couldn't be read.
//
// A panic inside the core never reaches the caller: the call logs it (see df_set_log) and
// returns its failure value instead: NULL, an empty buffer, false, -1 where -1 already means
// "couldn't answer", NaN for a double, or the fallback a function's comment names.

#ifndef DEEPFIELD_CORE_H
#define DEEPFIELD_CORE_H

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

/// The core's version, for the dev command line. Static; don't free it.
const char *df_core_version(void);

/// Where the core's panic messages go: `log` gets each one, borrowed for the call, on the
/// calling thread. NULL (the default) writes them to stderr. Each line names the function and
/// file:line; a site that keeps panicking is logged at its 1st, 10th, 100th... time.
void df_set_log(void (*log)(const char *message));
/// Panics inside the core and returns NULL, for --check-core to prove panics stay contained.
char *df_panic_for_test(void);

/// The log for bug reports (~/Library/Logs/DeepField/deepfield.log, crates/ffi/src/log.rs), which the
/// core's panics are written to as well. df_log_start starts the file, naming the process in each
/// line; it returns the file's path, or NULL with no log folder. Until then messages go to stderr.
/// Home folders show as ~ and latitude and longitude values are hidden in every line.
char *df_log_start(const char *process, bool verbose);
/// `level`: 1 error, 2 warning, 3 a notable event, 4 detail (kept with verbose logging only).
/// `site` (File.swift:12) rate limits a message repeated too often.
void df_log(int32_t level, const char *site, const char *message);
void df_log_set_verbose(bool on);
bool df_log_enabled(int32_t level);
/// The log folder, made if missing, or NULL.
char *df_log_dir(void);
/// Copy Diagnostics' text from {"app", "system", "gpu", "facts": [[name, value]...], "config"}:
/// those, a settings summary without Live Earth's place, and the recent log.
char *df_log_diagnostics(const char *info_json);
/// `deepfield logs ARGS` (a JSON list), printing to stdout and stderr; `config_json` (or NULL) is
/// the saved config for --with-settings. Returns the exit status.
int32_t df_cli_logs(const char *args_json, const char *config_json);

/// Reads a config as the core loads a saved one (missing keys take their defaults, a bad value
/// falls back alone) and writes it back out: what the core makes of the Mac's config.
char *df_config_normalize(const char *config_json);
/// The same for a config held in memory with some values changed: lenient and clamped, but old
/// saved colors aren't migrated, so a current color equal to one stays as it is.
char *df_config_normalize_live(const char *config_json);
/// The default config, as saved JSON.
char *df_config_default(void);
/// A config held in memory (JSON, read as is) switched from scene `leaving` to `scene` (SceneKind
/// raw values), as JSON: the old scene's tilt and own image settings are parked and the new
/// scene's brought in. The config's own "scene" is ignored, since the app asks once the field has
/// changed. NULL if the config doesn't parse or a scene is unknown.
char *df_config_set_scene(const char *config, const char *leaving, const char *scene);

/// A config held in memory, as saved-format JSON read as is (no migrations); NULL if it doesn't
/// parse. Bakes, frames and the questions below about a config take this handle, so the app
/// encodes a config, and the core parses it, once per change rather than once per question. A
/// NULL handle gets the call's failure value.
typedef struct DFConfig DFConfig;
DFConfig *df_config_new(const char *json);
void df_config_free(DFConfig *c);

/// The shared palette presets, as picks: a JSON array of {"name", "palette"}, the default first.
char *df_palette_presets(void);
/// Each star type's swatch color (its blackbody color), as a JSON object by StarType raw value.
char *df_star_colors(void);
/// Each scene's render recipe, as a JSON object by SceneKind raw value: {"fragment": its fragment
/// function, "bake": its bake kernel, "slots": the format of each bake texture slot (in texture
/// index order, a Metal pixel format name such as "rgba16Float", or null where the scene binds a
/// placeholder), "shellSlots": the same for a bake that traces the orbit shells}.
char *df_render_recipes(void);
/// Each scene's traits, as a JSON object by SceneKind raw value: {"listed": offered in the scene
/// lists, "extraBloom": glow added to the bloom setting, "drawsRealSky": the real sky over a place
/// on Earth, "hasTilt": a Tilt slider of its own, "hasPlanets": shows the orbiting planets,
/// "lensing": 0 none, 1 black hole, 2 wormhole}.
char *df_scene_traits(void);

/// The scene's color presets (`scene` is a SceneKind raw value), its default look first, as a
/// JSON array of {"name", "swatches": [RGB], "matches": whether the config wears it}. Empty for a
/// scene that uses the shared palette presets.
char *df_color_presets(const char *scene, const DFConfig *config);

/// The config with the scene's preset called `name` applied; NULL when there's no such preset.
char *df_color_preset_apply(const char *scene, const char *name, const DFConfig *config);

void df_string_free(char *s);

/// The sun's height in degrees at a place and moment (seconds since 1970), and the lit fraction
/// of the Moon; either out pointer may be NULL.
void df_sky_at(double latitude, double longitude, double unix_time, double *sun_elevation,
               double *moon_phase);

/// Every event kind by name, as JSON [{"name", "id", "scene": SceneKind raw value or null}].
char *df_event_kinds(void);

/// Why event kind `id` started at `t` couldn't be seen on a screen of any of `aspects` (the
/// config's sky is covered or too bright), or NULL if it could. NULL is also the failure value
/// (unknown `id`, a NULL config, `aspects` NULL with a nonzero count); `*ok` (may be NULL) is true
/// only when the question was answered.
char *df_event_hidden_reason(uint64_t id, const DFConfig *config, const double *aspects,
                             size_t aspect_count, double t, bool *ok);

/// When each event kind starts in the first `minutes`, as JSON [[id, name, [seconds]]] (`--list-events`).
char *df_events_list(uint64_t seed, double minutes, const DFConfig *config);

// Live Earth's data (crates/ffi/src/clouds.rs, crates/ffi/src/feeds.rs): the star map, the cloud history store,
// which fetches past clouds through the Mac's HTTP client and hands back maps (gray, 2048x1024)
// and flows (float32 pairs, 512x256) to upload, and the live feeds' store, which fetches and
// caches the cloud map and aurora forecast and hands back their image files.

typedef struct {
    uint8_t *data;
    size_t size;
} DFBuffer;

/// Frees a buffer a call below returned; the empty one (NULL, 0) is fine to free.
void df_buffer_free(DFBuffer b);

// Every call below that takes `data`/`size` bytes returns the empty buffer (NULL, 0) for a NULL
// `data`, a zero `size` or bytes that aren't the format it reads.

/// The star catalog (stars.bin) as the RGBA star map, df_star_map_width() wide and half as tall.
DFBuffer df_star_map(const uint8_t *data, size_t size);
/// A constant (4096), so it has no failure value of its own: a panic returns it too.
size_t df_star_map_width(void);

/// Whether an image of this size may be decoded.
bool df_image_size_ok(uint32_t width, uint32_t height);

/// The map's size in pixels, and the flow's in vectors (two float32 each); either out pointer may
/// be NULL. Callers size their textures from these rather than keeping their own copy.
void df_clouds_map_size(size_t *width, size_t *height);
void df_clouds_flow_size(size_t *width, size_t *height);

/// A store's network. `get` is one GET of `url`, giving up after `timeout` seconds; it runs on
/// the store's worker threads (or the caller's, while waiting), so it blocks until it has the
/// answer. On a 2xx answer of at most `max_bytes` it hands the body to `put(body, data, size)`,
/// in one or more pieces (each copied at once), and returns 0. It returns 1 when the answer is
/// longer than `max_bytes` (final: it isn't asked again), and 2 for any other failure, after
/// optionally putting a short reason as UTF-8 for the log. `release` is called once, when nothing
/// will call `get` again (which may be after the store is freed, while a download finishes).
typedef struct {
    void *ctx;
    int32_t (*get)(void *ctx, const char *url, size_t max_bytes, double timeout, void *body,
                   void (*put)(void *body, const uint8_t *data, size_t size));
    void (*release)(void *ctx);
} DFFetch;

/// The past clouds' cache, fetching and retries (deepfield_core::cloud_history::store).
typedef struct DFCloudStore DFCloudStore;

/// A texture the store hands out: layer 0 a map (width * height gray bytes, rows top down) or
/// 1 a flow (float32 pairs, little-endian), of source 0 GIBS or 1 GridSat, the frame at Unix
/// second `t`.
typedef struct {
    int32_t layer;
    int32_t source;
    int64_t t;
} DFCloudFrame;

/// What to draw: the maps either side, the motion between them, and how far from `a` to `b`
/// (0 to 1) the moment is.
typedef struct {
    DFCloudFrame a;
    DFCloudFrame b;
    DFCloudFrame flow;
    float fraction;
} DFCloudMoment;

/// A store over the history folder `dir`; NULL for a NULL or non-UTF-8 `dir` (`fetch.release` is
/// still called).
DFCloudStore *df_cloud_store_open(const char *dir, DFFetch fetch);
/// Whether requests wait for downloads (command-line renders) or make them in the background (the
/// app, the default).
void df_cloud_store_set_wait(const DFCloudStore *s, bool wait);
/// The frames for `date` (Unix seconds) seen from above the unit vector `home` at `distance` Earth
/// radii at wall-clock `now`, into `out`; false when the moment is too recent for past clouds or
/// its frames are still coming. After it, apply every df_cloud_store_change in order: the frames
/// `out` names are then all loaded. Threads sharing a store hold one lock across the request and
/// applying its changes, or one could draw a frame another hasn't uploaded yet.
bool df_cloud_store_request(const DFCloudStore *s, double date, double home_x, double home_y, double home_z,
                            double distance, double now, DFCloudMoment *out);
/// The next change to make, in order: upload `frame` from `bytes` (free them with df_buffer_free)
/// or, with `bytes` empty, drop it. False when there are none left (or for a NULL argument).
bool df_cloud_store_change(const DFCloudStore *s, DFCloudFrame *frame, DFBuffer *bytes);
/// After an upload the caller couldn't make a texture from: `frame` no longer counts as loaded,
/// and is handed out again after the usual wait for a failure (10 minutes).
void df_cloud_store_forget(const DFCloudStore *s, DFCloudFrame frame);
/// Fetches every frame and flow a span of `seconds` from `start` needs, as JSON {"source",
/// "ready", "pairs"}; NULL when the span's start is too recent for past clouds.
char *df_cloud_store_prefetch(const DFCloudStore *s, double start, double seconds, double home_x, double home_y,
                              double home_z, double distance, double now);
void df_cloud_store_free(DFCloudStore *s);

/// Live Earth's live feeds, feed 0 the cloud map and 1 the aurora forecast: when to fetch them,
/// their cache and the bundled copies (deepfield_core::live_earth_feeds::FeedStore). Calls with a
/// NULL store or another feed index do nothing and return false, NULL or the empty buffer.
typedef struct DFFeedStore DFFeedStore;

/// A store over the cache folder `dir`, with the bundled copies in `bundled_dir` (may be NULL);
/// NULL for a NULL or non-UTF-8 `dir` (`fetch.release` is still called).
DFFeedStore *df_feed_store_open(const char *dir, const char *bundled_dir, DFFetch fetch);
/// Whether the store may fetch, and read the cache (both on at first; command-line renders turn
/// them off, so they come out the same every time).
void df_feed_store_set_options(const DFFeedStore *s, bool network, bool cache);
/// The feed's new image file (a JPEG or PNG) to make its texture from, with its id into `id` (may
/// be NULL), or the empty buffer when there's none: the cached copy (or the bundled one) first,
/// then each fetched copy once. Starts a fetch in the background when the data is out of date.
/// Call it on every frame the layer is on, and answer each image by its id with
/// df_feed_store_accept or df_feed_store_reject: a fetched copy is saved to the cache only once
/// accepted.
DFBuffer df_feed_store_update(const DFFeedStore *s, int32_t feed, uint64_t *id);
/// After the caller made a texture from image `id`: a fetched copy is saved to the cache now. The
/// cache file now holding the image (free with df_string_free), or NULL when none does (the
/// bundled copy, an id not waiting for an answer, or a save that failed).
char *df_feed_store_accept(const DFFeedStore *s, int32_t feed, uint64_t id);
/// After image `id`, which the caller couldn't make a texture from: a cached copy gives way to the
/// bundled one (from the next update), and a fetched one counts as a failed fetch and isn't saved.
void df_feed_store_reject(const DFFeedStore *s, int32_t feed, uint64_t id);
/// Whether the feed's data has been fetched, with when (Unix seconds) into `fetched`, and whether
/// the last attempt to update it failed into `failed`; either out pointer may be NULL.
bool df_feed_store_status(const DFFeedStore *s, int32_t feed, double *fetched, bool *failed);
/// Fetches the feed now and waits (`--fetch-live-earth`): the image, with its id into `id`, as
/// df_feed_store_update gives one (saved only once accepted), or the empty buffer when it failed.
DFBuffer df_feed_store_fetch(const DFFeedStore *s, int32_t feed, uint64_t *id);
void df_feed_store_free(DFFeedStore *s);

// User presets (crates/ffi/src/presets.rs), as JSON {"id", "name", "config", "includesPlace"}; the
// current settings as a handle.

/// The config `preset` makes over `current` (which keeps its frame rate, lock screen and place).
char *df_preset_apply(const char *preset_json, const DFConfig *current);
/// 1 if `current` is the preset's look, 0 if not, -1 if the preset doesn't parse or `current` is NULL.
int32_t df_preset_matches(const char *preset_json, const DFConfig *current);
/// A `.deepfield` file for the preset; without `include_place` it holds the default place.
char *df_preset_file(const char *preset_json, bool include_place);
/// A preset from a saved list entry or a `.deepfield` file's JSON, read leniently; NULL if it isn't one.
char *df_preset_read(const char *json);

// The Mac's saved settings, presets and schedule (crates/ffi/src/saved.rs), kept in UserDefaults under
// the core's rule for a saved document (crates/core/src/saved.rs): one that doesn't read is never lost.
// The app hands over the stored bytes (NULL when there are none) for each call and stores what
// comes back. `kind` is "config", "presets" or "schedule"; NULL for any other.

/// What's stored: {"state": "read" | "missing" | "unreadable", "reason": why it doesn't read or
/// null, "value"}. For "config" the value is the config's JSON (a string) when it read, else null,
/// and the app uses its defaults. For "presets" it is a list of each readable preset's JSON (as
/// strings), plus "note": what to tell the user about entries or a list this version can't read
/// (which every save keeps as they were), or null. For "schedule" it is the schedule's JSON (a
/// string, without the entries this version can't read) when it read, else null, plus "unread":
/// how many entries were left out (which every save keeps as they were).
char *df_saved_read(const char *kind, const uint8_t *stored_bytes, size_t stored_len);
/// What to store to save `value` (the config's JSON, a JSON list of every preset, or the
/// schedule's JSON) over what's stored: {"write": the text to store, "keep": true when the stored
/// bytes don't read and must be kept apart first}, or {"error": why nothing is to be stored}. A
/// config, preset list or schedule that doesn't read is kept and saved over (Windows' presets.json,
/// a file the user can fix, isn't); preset and schedule entries that don't read are written back
/// as they were. `rejected` is NULL, or why the app couldn't use the config or schedule that read,
/// which is then kept like one that doesn't.
char *df_saved_write(const char *kind, const uint8_t *stored_bytes, size_t stored_len, const char *value_json,
                     const char *rejected);

// The command line's parser, help and completion scripts (crates/ffi/src/cli.rs). Argument lists are
// JSON lists of strings. A call that can fail returns {"error": message} instead of its result.
// df_cli_route, df_cli_parse and df_cli_number return NULL when an argument is NULL, isn't UTF-8
// or isn't the JSON expected.

/// What `deepfield ARGS` does first: {"out", "err", "code"} when that's all (help, the version, a
/// completion script, an unknown command), or {"run": name, "service": bool} for the app to run.
char *df_cli_route(const char *args_json, const char *version);
/// Whether `name` is one of the commands.
bool df_cli_is_command(const char *name);
/// One command's options: {"positional", "options" (last value each), "all" (every value), "flags"}.
char *df_cli_parse(const char *args_json, const char *values_json, const char *flags_json);
/// {} if an option's value is a number (a whole one with `whole`), else {"error"}. It only checks;
/// the caller reads the text, since Foundation's JSON reader rounds 17-digit numbers.
char *df_cli_number(const char *option, const char *text, bool whole);
/// `deepfield render`'s plan: {"notes", "plan"} or {"notes", "error"}. The context is {"cwd",
/// "home", "display": [w, h], "presets", "base"}, base being the settings without --defaults.
char *df_cli_render_plan(const char *args_json, const char *context_json);
/// The app, as the command verbs see it: `call` takes a request, JSON {"do": what, ...}, carries
/// it out and returns the answer as JSON in a string from malloc (the core frees it), with
/// {"error": message} for a change that failed. crates/ffi/src/cli.rs lists the requests.
typedef struct {
    void *ctx;
    char *(*call)(void *ctx, const char *request);
} DFCliApp;

/// A verb that reads or changes the wallpaper: {"out", "err", "code"}. The context is {"running",
/// "config", "presets", "cwd", "home"}; the rest the app answers through `app`, during the call.
/// Both return NULL for unreadable input. For render's plan and the `preset` verb that includes
/// any saved preset that doesn't read (the list `preset` saves replaces the app's, so none may
/// be dropped on the way in); the other verbs leave such a preset out, or never read the list.
char *df_cli_service(const char *name, const char *args_json, const char *context_json, DFCliApp app);

// The command line's settings by key (crates/ffi/src/keys.rs), for what the Mac still does itself.
// Configs are their saved JSON; lists are JSON lists of strings. A call that can fail returns
// {"error": message} instead of its result.

/// The keys `deepfield keys` lists: every one with `all`, else the scene's own and the image settings.
char *df_keys_names(const char *config_json, bool all);
/// A JSON value as the command line prints JSON.
char *df_keys_json(const char *value_json, bool pretty);
/// A number for people: whole numbers without a decimal point.
char *df_keys_number(double x);
/// The config with KEY=VALUE arguments applied: {"config", "warnings"}.
char *df_keys_apply(const char *config_json, const char *args_json, bool listed_only);

// The schedule (crates/ffi/src/schedule.rs): passed as the Mac's own JSON, with its local calendar.
// Times are Swift reference seconds (from 2001); days count from 1970-01-01.

typedef struct {
    void *ctx;
    int64_t (*local_day)(void *ctx, double t);
    bool (*start)(void *ctx, int64_t day, int64_t minute, double *out);
    /// `t` as the status line shows it, as UTF-8 in `buf` (no NUL); returns the bytes written.
    size_t (*describe)(void *ctx, double t, double now, char *buf, size_t len);
} DFCalendar;

/// The entry due at `date` as JSON {"entry", "key", "next"}, or "null" for none.
char *df_schedule_slot(const char *json, double date, DFCalendar cal);
/// `new` as it runs when it replaces `old` at `now` (a running rotation keeps its entry).
char *df_schedule_continued(const char *new_json, const char *old_json, double now);
/// The Schedule section's status line. `presets_json` is an array of presets; `last_slot` and
/// `last_look` (a config) are the last switch's, or NULL.
char *df_schedule_status(const char *schedule_json, const char *config_json, const char *presets_json,
                         const char *last_slot, const char *last_look, bool focus_active, double now,
                         DFCalendar cal);
/// Runs the schedule at `now`: {"switch": {"config", "seconds", "style"} or null, "next", "state"}.
/// `state_json` is {"lastSlot", "lastLook": {"slot", "config"}} as last saved, either key missing
/// for none; `fade` false cuts straight over. NULL if an input doesn't parse.
char *df_schedule_evaluate(const char *schedule_json, const char *config_json, const char *presets_json,
                           const char *state_json, bool fade, double now, DFCalendar cal);
/// The last switch's state (as `state_json` above) after the schedule is edited from `old` to
/// `new`: turning it on forgets the slot, so the current entry shows now. NULL if an input doesn't parse.
char *df_schedule_changed(const char *old_json, const char *new_json, const char *state_json);
/// Days from 1970-01-01 for a Gregorian date (0 after a panic).
int64_t df_days_from_civil(int64_t year, int64_t month, int64_t day);
/// The Gregorian date of a day from 1970-01-01; any out pointer may be NULL. After a panic the
/// outputs are left as they were.
void df_civil_from_days(int64_t days, int64_t *year, int64_t *month, int64_t *day);

// Per-scene settings (crates/ffi/src/customization.rs). Configs come in as handles and go out as JSON;
// scenes are raw names ("blackHole").

/// The config with the scene's own settings back at their defaults.
char *df_scene_reset(const DFConfig *config, const char *scene);
/// 1 if any of the scene's own settings differ from their defaults, 0 if not, -1 for a NULL
/// config or no such scene.
int32_t df_scene_customized(const DFConfig *config, const char *scene);
/// The scene's own saved keys as a JSON array, its colors as "palette.<color>".
char *df_scene_keys(const char *scene);
/// The saved settings the active scene's look depends on, as a JSON object.
char *df_visible_settings(const DFConfig *config);
/// What a still of the scene can't show, as JSON {"keys", "palette"}.
char *df_unused_in_stills(const char *scene);
/// For each scene in `scenes` (a JSON array of raw names), the tilt and image settings the config
/// has once switched to it, as JSON {scene: {"tilt", "image"}}: every gallery still's in one call.
/// NULL for a NULL config, a list that doesn't parse or an unknown scene.
char *df_scene_switches(const DFConfig *config, const char *scenes);

// The settings windows' words and named choices (crates/ffi/src/catalog.rs). Configs come in as handles
// and go out as JSON.

/// The message `id` from the core's Fluent files, in the app's language, filled in from
/// `args_json`, a JSON object of strings and numbers (NULL for none). NULL if the arguments don't
/// read; an id the files don't have comes back as itself.
char *df_text(const char *id, const char *args_json);
/// Option titles, scene blurbs and notes, detections, air presets, tweaks, transitions and sliders, as JSON.
char *df_ui_catalog(void);
/// The note under the scene's own controls, as JSON {"note": text or null}.
char *df_scene_note(const DFConfig *config);
/// The choice the config shows in `list` ("detection" or "air"), as JSON {"name": name or null}.
char *df_named_choice(const char *list, const DFConfig *config);
/// The config with `list`'s choice `name` applied; NULL for no such choice.
char *df_named_choice_apply(const char *list, const char *name, const DFConfig *config);
/// The welcome guide's tweaks for the config's scene, as JSON {"tweaks": [{"id", "on"}], "canUndo"}.
char *df_tweaks(const DFConfig *config, const DFConfig *base);
/// The config with tweak `id` turned on, or off back to `base`'s settings.
char *df_tweak_toggle(const char *id, const DFConfig *config, const DFConfig *base);
/// The config with tweak `id` on, whether or not it was.
char *df_tweak_apply(const char *id, const DFConfig *config);
/// The config with every tweak's settings back at `base`'s.
char *df_tweaks_undo_all(const DFConfig *config, const DFConfig *base);
/// How slider `id`'s value reads beside it ("4.0 min").
char *df_slider_text(const char *id, double value);
/// The ids of the sliders the config hides, as a JSON array.
char *df_sliders_hidden(const DFConfig *config);
/// The style a switch draws for `style` (Random picks one of the others), as a raw name.
char *df_transition_resolved(const char *style);
/// `df_transition_resolved`, and with `calm` (reduced motion, `df_motion`) a style that moves the
/// picture becomes a dissolve.
char *df_transition_for_motion(const char *style, bool calm);

// Still plans (crates/ffi/src/still.rs): the phone export's and the lock screen still's, as JSON, for a
// config handle.

/// The phone models, as JSON [{"key", "name", "width", "height"}].
char *df_phone_models(void);
/// A phone side clamped to the export's range (320 to 4096; 320 after a panic).
int64_t df_phone_clamped_side(int64_t v);
/// The phone export's automatic cell size for a desktop cell size (`desktop` after a panic).
int64_t df_phone_auto_pixel_size(int64_t desktop);
/// The phone export's plan for a config and MobileOptions JSON {"width", "height", "smooth",
/// "pixelSize", "framing", "motionSpeed"}, as JSON {"config", "width", "height", "factor",
/// "nearest", "stillTime", "loop": {"duration", "fps", "fade", "speed"}, "baseName"}.
char *df_phone_plan(const DFConfig *config, const char *options_json);
/// Moves 4-byte pixels `a` (rows `width` wide, color first) towards `b` by `weight`, in place:
/// cell by cell along a Bayer threshold when `cells`, else a cross-fade. `a` and `b` each hold
/// `len` bytes; nothing changes for a NULL pointer or a zero `width`. After a panic `a` may be
/// partly moved.
void df_phone_dissolve(uint8_t *a, const uint8_t *b, size_t len, uint32_t width, double weight, bool cells);
/// What the lock screen still depends on, as a config's JSON: equal looks need no new still.
char *df_lock_still_look(const DFConfig *config);
/// The moment the lock screen still shows; NaN for a NULL config.
double df_lock_still_time(const DFConfig *config);
/// The lock screen still for a `width` x `height` screen, as JSON {"config", "time", "factor", "nearest"}.
char *df_lock_still_plan(const DFConfig *config, uint32_t width, uint32_t height);

// Bakes and frames (crates/ffi/src/frame.rs): every buffer the CPU hands the GPU, as bytes in the
// layouts shaders/gpu_layouts.def generates for both languages. Handles are freed by their
// df_*_free; bytes stay valid until their handle is freed.

typedef struct DFEvents DFEvents;
typedef struct DFBake DFBake;
typedef struct DFFrame DFFrame;

typedef struct {
    const void *data;
    size_t size;
} DFBytes;

/// Whether a bake for this config traces the orbit shells (lensed scenes with planets); false for NULL.
bool df_config_needs_shells(const DFConfig *c);
/// The camera's elevation in degrees for the config's scene: its tilt, the galaxy's or tidal
/// disruption's viewing angle, or the default for a scene without one; NaN for NULL.
double df_config_camera_tilt(const DFConfig *c);

/// What the wallpaper does about the system's reduced motion setting (crates/core/src/motion.rs).
typedef struct {
    double rate;    // scene seconds per real second
    bool calm;      // no sudden brightenings, twinkles or blinking pulsars (DFFrameInput.calm)
    bool still;     // hold one frame, as a paused wallpaper does
} DFMotion;

/// The adjustments for config `c` while the system's reduce motion setting is
/// `system_reduce_motion`; full motion (rate 1, neither calm nor still) for NULL.
DFMotion df_motion(const DFConfig *c, bool system_reduce_motion);

/// An event schedule; `enabled` false stops the shared sky events only.
DFEvents *df_events_new(uint64_t seed, bool enabled);
void df_events_free(DFEvents *e);

/// The moment Live Earth shows (Unix seconds) at `elapsed` on the scene's clock: `wall_clock`, or
/// the time `c` freezes it at, run forward `time_lapse` Earth seconds per scene second (0: real
/// time). The frames' formula, for the app outside them; `wall_clock` for a NULL `c`.
double df_live_earth_date(const DFConfig *c, double elapsed, double wall_clock, double time_lapse);

/// Where `c`'s scene looks at Earth from at `date` (Unix seconds): the unit point below the camera
/// in `point` (3 doubles: x, y, z) and the distance from Earth's center in Earth radii, returned.
/// Live Earth's chosen place and distance, or the Moon's for Earth from the Moon. 0 and `point`
/// untouched for a NULL `c`.
double df_live_earth_viewpoint(const DFConfig *c, double date, double *point);

/// The Time footer of Live Earth, Earth from the Moon and Live Moon for `c`'s scene, for the
/// moment it shows at `now` (Unix seconds). Freed with df_string_free; NULL for a NULL `c`.
char *df_live_earth_sky_note(const DFConfig *c, double now);

/// NULL for a NULL `c`. The getters below return empty bytes (NULL, 0) or false for a NULL `b`.
DFBake *df_bake(const DFConfig *c, uint32_t width, uint32_t height);
DFBytes df_bake_params(const DFBake *b);   // BakeParams
DFBytes df_bake_scene(const DFBake *b);    // SceneParamsGPU (the star meets black hole's disk)
bool df_bake_shells(const DFBake *b);      // whether the bake traced the orbit shells
void df_bake_free(DFBake *b);

/// A desktop's shader clock, shared by its screens: where the looks' clocks count from, restarted
/// only where nobody sees the jump (DesktopClock in crates/core/src/scene_params.rs).
/// A NULL clock or config is ignored: `df_clock_base` gives 0 (a render's base), `df_clock_seen` and
/// `df_clock_cut` do nothing, `df_clock_transition` gives 0 and sets `before` to 0.
typedef struct DFClock DFClock;
DFClock *df_clock_new(void);
void df_clock_free(DFClock *k);
double df_clock_base(const DFClock *k);
/// At `now`: whether any of the desktop's screens shows, whether the displays sleep or the
/// session isn't active.
void df_clock_seen(DFClock *k, double now, bool any_shows, bool asleep);
/// `c`'s scene cutting in at `now`; nothing if the clock last restarted for that scene (a new
/// monitor or pixel size baking again for the scene already showing).
void df_clock_cut(DFClock *k, double now, const DFConfig *c);
/// Transition `id` to `c`'s look starting at `start`: returns the incoming look's base and puts
/// the outgoing look's in `before`; the same for every screen asking with the same id.
double df_clock_transition(DFClock *k, uint64_t id, double start, const DFConfig *c, double *before);

/// A frame's inputs. `size` is `sizeof(DFFrameInput)`, so the core can tell a caller built
/// before a field was added; new fields go at the end.
typedef struct {
    size_t size;
    double elapsed;             // seconds on the scene's clock
    double clock_base;          // where the shaders' clock counts from (df_clock_base; 0 for a render)
    uint32_t width;             // the target's size in pixels
    uint32_t height;
    const DFEvents *events;
    const uint64_t *demo_ids;   // the events started by hand: kind id and start, `demo_count`
    const double *demo_starts;  // each (a NULL array means none)
    size_t demo_count;
    double orbit_time;          // planets and star orbits held at this time; negative: none
    double wall_clock;          // now, as Unix seconds, read once for the frame (Live Earth)
    double earth_time_lapse;    // Live Earth's Earth seconds per scene second; 0: real time
    bool bloom_on;              // whether the bloom passes run
    bool calm;                  // reduced motion's calm: no sudden brightenings, twinkles or blinking pulsars
} DFFrameInput;

/// The frame `input` describes, over `bake`. NULL if `c`, `bake`, `input` or `input->events` is
/// NULL, or if `input->size` is smaller than the core's DFFrameInput.
DFFrame *df_frame(const DFConfig *c, const DFBake *bake, const DFFrameInput *input);

/// Values for `df_frame_buffer`'s `which`, which is a plain `uint32_t` so a stray value is never
/// an invalid enum.
typedef enum {
    DFFrameParams,
    DFFramePalette,
    DFFrameEvents,
    DFFrameGalaxy,
    DFFrameScene,
    DFFramePlanets,     // lists: any number of items, possibly none
    DFFrameStars,
    DFFrameLights,
    DFFrameSkyPlanets,
    DFFrameLabels,
} DFFrameBuffer;

/// Empty (NULL, 0) for a NULL `f` or a `which` that names no buffer.
DFBytes df_frame_buffer(const DFFrame *f, uint32_t which);
void df_frame_free(DFFrame *f);

#ifdef __cplusplus
}
#endif

#endif
