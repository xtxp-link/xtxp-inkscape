// SPDX-License-Identifier: GPL-2.0-or-later
/** @file
 * The XTXP muppet's C interface (Rust crate xtxp-inkscape-core, rust/).
 *
 * Strings are UTF-8. Every returned char* is freed with xtxp_string_free.
 * A failing call returns NULL or -1 and, where it takes err, sets *err to
 * a message the caller frees. JSON shapes are in rust/src/local.rs
 * (LocalOp), rust/src/patch.rs (Patch, Child) and rust/src/live.rs (Status).
 */
#ifndef INKSCAPE_XTXP_CORE_H
#define INKSCAPE_XTXP_CORE_H

#ifdef __cplusplus
extern "C" {
#endif

typedef struct XtxpBridge XtxpBridge;

/** Opens the session kept in dir; a new one gets address as its only remote. */
XtxpBridge *xtxp_open(const char *dir, const char *address, char **err);
/** Stops following, writes what's unsaved, and frees the bridge. */
void xtxp_close(XtxpBridge *b);
void xtxp_string_free(char *s);

/** 1 when the session holds no document yet, 0 otherwise, -1 on failure. */
int xtxp_is_empty(XtxpBridge *b);
/** The drawing as SVG, every element marked data-xtxp-node="client:clock". */
char *xtxp_snapshot(XtxpBridge *b);
/** Applies a JSON array of local ops as one pending change; live != 0 for a
 *  drag in progress. Returns a JSON array of the keys of created elements. */
char *xtxp_apply_local(XtxpBridge *b, const char *ops_json, const char *summary, int live, char **err);
/** Remote changes since the last look, as a JSON array of patches. */
char *xtxp_take_patches(XtxpBridge *b);

/** Follows the first remote on a thread of its own; on_change(user) is
 *  called from that thread whenever something arrived or the status changed. */
int xtxp_start_follow(XtxpBridge *b, void (*on_change)(void *user), void *user);
void xtxp_stop_follow(XtxpBridge *b);

/** {"paused":bool,"connected":bool,"pending":[str],"remotes":[{"address","connected","last_error"}]} */
char *xtxp_status(XtxpBridge *b);
int xtxp_set_paused(XtxpBridge *b, int paused);
/** One merge with every remote now. Blocks on the network: call it off the UI thread. */
int xtxp_merge_now(XtxpBridge *b, char **err);
int xtxp_add_remote(XtxpBridge *b, const char *address, char **err);
int xtxp_remove_remote(XtxpBridge *b, const char *address);
/** Writes anything not yet on disk; call every couple of seconds and on close. */
int xtxp_flush(XtxpBridge *b);
/** Starts an empty session from svg (tests and tools). */
int xtxp_seed(XtxpBridge *b, const char *svg);

#ifdef __cplusplus
}
#endif

#endif // INKSCAPE_XTXP_CORE_H
