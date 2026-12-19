/* Copyright 2023--present rgconf developers */
#ifndef RGCONF_H
#define RGCONF_H

#include <stdint.h>

#define RGCONF_ABI_VERSION_MAJOR 0
#define RGCONF_ABI_VERSION_MINOR 2
#define RGCONF_ABI_VERSION_PATCH 0
#define RGCONF_ABI_VERSION \
    ((RGCONF_ABI_VERSION_MAJOR << 16) | (RGCONF_ABI_VERSION_MINOR << 8) | RGCONF_ABI_VERSION_PATCH)

#ifdef __cplusplus
extern "C" {
#endif

/* Numeric ABI. The macros above are the compile time contract. */
uint32_t rgconf_abi_version(void);

/* Pointer from the last failing call on this thread. Empty when the last
 * call succeeded. Invalidated by the next rgconf call on this thread.
 * NULL only if the thread-local slot cannot be read. Do not rgconf_free it. */
const char *rgconf_last_error(void);

/* Release a buffer written through an out_text argument. NULL is a no-op.
 * Do not free rgconf_last_error(), and do not free the same pointer twice.
 * On failure, out_text entry points store NULL when out_text is non-NULL. */
void rgconf_free(char *ptr);

/* Resolve an INI document. On success *out_text is a heap buffer of
 * `key=value` lines and the return value is 0. */
int rgconf_resolve_ini(const char *profile, const char *text, const char *path, char **out_text);

/* Resolve an INI document into a JSON object keyed by canonical parameter name.
 * The caller releases the returned buffer with rgconf_free. */
int rgconf_resolve_ini_fields_json(const char *profile, const char *text, const char *path, char **out_text);

/* Resolve an INI document into a detailed JSON envelope containing value,
 * provenance status, layer, origin, via, unit, and mutability per field. */
int rgconf_resolve_ini_detailed_json(const char *profile, const char *text, const char *path, char **out_text);

/* Resolve a TOML document. */
int rgconf_resolve_toml(const char *profile, const char *text, const char *path, char **out_text);

/* Resolve a TOML document into a JSON object keyed by canonical parameter name. */
int rgconf_resolve_toml_fields_json(const char *profile, const char *text, const char *path, char **out_text);

/* Resolve a TOML document into a detailed JSON envelope with provenance. */
int rgconf_resolve_toml_detailed_json(const char *profile, const char *text, const char *path, char **out_text);

/* Resolve a TOML document layered with CLI flag overrides into a detailed JSON envelope.
 * toml_text NULL is an empty document. path NULL is "config.toml".
 * argc must be >= 0 and at most 4096. argv may be NULL only when argc is 0.
 * On failure the return is non-zero and *out_text is NULL when out_text is non-NULL. */
int rgconf_resolve_toml_with_cli_json(
    const char *profile,
    const char *toml_text,
    const char *path,
    int argc,
    const char *const *argv,
    char **out_text);

/* Resolve a JSON document into a JSON object keyed by canonical parameter name. */
int rgconf_resolve_json_fields_json(const char *profile, const char *text, const char *path, char **out_text);

/* Export the schema-derived parameter catalog (types, defaults, aliases, bounds, CLI flags) as JSON. */
int rgconf_catalog_json(char **out_text);

/* Export resolved default values for a named compatibility profile as JSON. */
int rgconf_profile_defaults_json(const char *profile, char **out_text);

/* Resolve sectioned eOn JSON (including INI-derived string values) for LI-NEB.
 * Canonical search groups and registered INI aliases share the catalog's
 * validation. Unrelated host fields are ignored. Release output with rgconf_free. */
int rgconf_resolve_lineb_sections_json(const char *profile, const char *text, const char *path, char **out_text);

/* Resolve LI-NEB fields from a host INI using the same section scope. */
int rgconf_resolve_lineb_ini_fields_json(const char *profile, const char *text, const char *path, char **out_text);

/* Apply one runtime edit to a fresh profile resolution.
 * checkpoint is 0 for a live call and 1 for a checkpoint restart.
 * Any other checkpoint value fails and leaves *out_text NULL. */
int rgconf_apply_edit(const char *profile, const char *key, const char *value, int checkpoint, char **out_text);

#ifdef __cplusplus
}
#endif

#endif /* RGCONF_H */
