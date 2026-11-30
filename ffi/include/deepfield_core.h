// The C interface to deepfield-core (ffi/src/lib.rs), for the Mac app. Written by hand: the
// surface is small, and data crosses it as JSON in the saved config's format, so it stays the
// contract it already is between the apps.
//
// Strings passed in are UTF-8 and borrowed for the call. A string returned is the caller's, freed
// with df_string_free; NULL means the input couldn't be read.

#ifndef DEEPFIELD_CORE_H
#define DEEPFIELD_CORE_H

#ifdef __cplusplus
extern "C" {
#endif

/// The core's version, for the dev command line. Static; don't free it.
const char *df_core_version(void);

/// Reads a config as the core loads a saved one (missing keys take their defaults, a bad value
/// falls back alone) and writes it back out: what the core makes of the Mac's config.
char *df_config_normalize(const char *config_json);

/// The scene's color presets (`scene` is a SceneKind raw value), its default look first, as a
/// JSON array of {"name", "swatches": [RGB], "matches": whether the config wears it}. Empty for a
/// scene that uses the shared palette presets.
char *df_color_presets(const char *scene, const char *config_json);

/// The config with the scene's preset called `name` applied; NULL when there's no such preset.
char *df_color_preset_apply(const char *scene, const char *name, const char *config_json);

void df_string_free(char *s);

#ifdef __cplusplus
}
#endif

#endif
