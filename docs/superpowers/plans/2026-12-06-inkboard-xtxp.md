# Inkboard XTXP Edition Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Inkscape 1.4 joins a live XTXP document both ways: local edits (including drags, streamed while dragging) reach the Worker, and remote edits appear in Inkscape, with the Android app's `< + >` bar.

**Architecture:** This repository is an overlay on Inkscape, not a full copy of its history. `scripts/` fetch Inkscape 1.4.x at a pinned commit, copy `src/xtxp/` in and apply the small hook patches in `patches/`. The sync logic is a Rust static library (`rust/`, crate `xtxp-inkscape-core`) built on the Android app's crate `xtxp-mobile` (Session, follow, Address), exposed to C++ through a hand-written C header. The C++ module ports Inkboard's shape: an XML subtree observer (Inkboard's `InkboardDocument`), a node map keyed by Xmesh node ids (`KeyNodeTable`), op building (`MessageUtilities`) and a session object (`SessionManager`) that now talks XTXP.

**Tech Stack:** Rust 2021 (xtxp-mobile at xtxp-android `46a5ba1`, which pins xtxp-rs `5b6ad49`), serde_json; C++17, CMake, GTK3/gtkmm 3, Inkscape 1.4.x `fade672`; gtest (Inkscape's `testfiles/`).

**Spec:** Claude Doc "Inkboard XTXP edition: design", https://claude.ai/artifact/X1MDLkyAx4fa5TRDnmXon7

## Global Constraints

- Base: Inkscape branch `1.4.x` at commit `fade672`; GPL-2.0-or-later for everything under `src/xtxp/` and `patches/`.
- Rust core depends on `xtxp-mobile` from `https://github.com/xtxp-link/xtxp-android` at rev `46a5ba101b7116e808baafc255fd16f5a5f37af1`; no second XTXP implementation in C++.
- Element identity is the Xmesh `NodeId`, written `client:clock` (`xtxp_mobile::tree::node_key`), carried on loaded/inserted XML as attribute `data-xtxp-node` (`tree::NODE_ATTR`). That attribute never reaches the shared document.
- Session directory: `<Glib::get_user_data_dir()>/inkscape/xtxp/<address with every non [A-Za-z0-9._-] char replaced by _>/`, files `state.ydoc` and `meta.json` (same format as the Android `Session`).
- Default remote: `xtxp-worker.campey.workers.dev/xtxp-logo@main` (`xtxp_mobile::session::DEFAULT_REMOTE`). Addresses also accept `https://host/d/{doc}/`; missing `@session` = `@main`.
- Never synced: the `sodipodi:namedview` element and its subtree; attributes `inkscape:version`, `sodipodi:docname`, `inkscape:export-filename`, `inkscape:export-xdpi`, `inkscape:export-ydpi`, `data-xtxp-node`.
- Live drag updates: at most one per (element, attribute) per 50 ms; the final value is always sent on release.
- Remote edits are applied with the observer muted and inside `DocumentUndo::ScopedInsensitive`, so Ctrl+Z never reverts them.
- Bar semantics (Android, confirmed by David 2026-11-17): `<` pauses merging both ways and shows pending changes; `+` merges both ways now; `>` lists remotes `{host}/{path}@{name}` with connection state, add/remove.
- No offline sample start: a session that is empty locally is filled from the remote before the document opens.

## Review Focus

1. Text nodes and nodes Inkscape keeps but the shared doc lacks (namedview, whitespace) shift child indexes: an edit must still land on the right element. Pinned in Task 2 (`resolve_skips_unsynced_siblings`) and Task 7 (`index_counts_only_mapped_siblings`).
2. A remote change to the attribute being dragged arrives mid-drag: the local value must not jump back. Pinned in Task 3 (`queued_remote_attr_does_not_clobber_local`).
3. The network drops or the laptop sleeps: status shows offline, edits stay pending, follow reconnects with backoff. Pinned in Task 4 (`follow_reconnects_after_drop`).
4. Inkscape rewrites its own bookkeeping attributes on open and save: none of it may be sent. Pinned in Task 7 (`ignores_inkscape_bookkeeping`).
5. Ctrl+Z of a local edit must go out as a normal edit, not be swallowed by the mute. Pinned in Task 7 (`undo_of_local_edit_is_sent`).

---

### Task 1: Rust core crate: open a session and export a snapshot

**Files:**
- Create: `rust/Cargo.toml`, `rust/src/lib.rs`, `rust/src/bridge.rs`, `rust/tests/bridge.rs`, `.gitignore`, `README.md`

**Interfaces:**
- Produces: `pub struct Bridge`; `Bridge::open(dir: &Path, address: &str) -> Result<Bridge, XtxpError>` (sets `address` as the only remote when the session is new); `Bridge::snapshot(&self) -> String` (canonical SVG with `data-xtxp-node` on every non-reserved element, i.e. `xmesh::canonical(&tree::marked(..))`); `Bridge::flush(&self) -> Result<(), XtxpError>` writes `state.ydoc` + `meta.json`. Also `pub(crate) fn session(&self) -> &Mutex<Session>`.

- [ ] Step 1: Test `snapshot_of_seeded_session_marks_elements`: open a temp dir, merge `Xmesh::seed(SAMPLE_SVG)` into the session, assert snapshot contains `id="sun"` and `data-xtxp-node="`.
- [ ] Step 2: Test `reopen_keeps_state`: flush, reopen same dir, snapshots equal.
- [ ] Step 3: Run `cargo test` in `rust/`, expect both FAIL; implement; expect PASS.
- [ ] Step 4: Commit `Rust core: open a session and export a snapshot`.

### Task 2: Local ops keyed by node, with live coalescing

**Files:**
- Create: `rust/src/local.rs`; Test: `rust/tests/local.rs`

**Interfaces:**
- Consumes: `Bridge` (Task 1).
- Produces (serde, `#[serde(tag = "op", rename_all = "lowercase")]`):
  `LocalOp::Attr { node: String, name: String, value: Option<String> }` (None removes),
  `LocalOp::Insert { parent: String, index: u32, xml: String }` (`index` among the parent's synced children),
  `LocalOp::Remove { node: String }`,
  `LocalOp::Move { node: String, parent: String, index: u32 }`,
  `LocalOp::Text { parent: String, index: u32, value: String }` (replace the text child at `index`, insert one if missing).
  `Bridge::apply_local(&self, ops: &[LocalOp], summary: &str, live: bool) -> Result<Vec<String>, XtxpError>` returns the keys of inserted elements in document order. `live == true`: no disk write, and a pending entry with the same summary that is also live is replaced, not appended. `live == false`: writes to disk at most every 2 s (and on `flush`). Bumps `Session::revision`.

- [ ] Step 1: Tests: `attr_sets_and_removes`, `insert_returns_new_keys_in_order`, `move_between_groups`, `text_replaces_content`, `resolve_skips_unsynced_siblings` (parent has a text child before the target element: `index` counts synced children only, edit lands on the element), `live_drag_is_one_pending_change` (30 live attr ops then one final non-live one: `pending.len() == 1`), `live_ops_do_not_write_state` (state.ydoc mtime unchanged after live ops).
- [ ] Step 2: Run, FAIL; implement key→path with the same walk as `tree::locate` (path = child indexes from the root element, as `xmesh::Op` uses), attribute names converted with `xmesh::names` the way `canonical` prints them; PASS.
- [ ] Step 3: Commit `Local edits keyed by node, live drags coalesced`.

### Task 3: Remote patches since the last look

**Files:**
- Create: `rust/src/patch.rs`; Test: `rust/tests/patch.rs`

**Interfaces:**
- Produces: `Patch::Attr { node, name, value: Option<String> }` and `Patch::Children { node, children: Vec<Child> }` with `Child::Keep { key }`, `Child::Text { value }`, `Child::New { xml }` (marked XML), serde tagged like Task 2. `pub fn diff(prev: &[IdNode], cur: &[IdNode]) -> Vec<Patch>`: a `Children` patch for every element whose child list differs (by key / text / kind), `Attr` patches for changed attributes of elements in both trees, parents before children. `Bridge::take_patches(&self) -> Vec<Patch>` diffs the last shown tree against now and stores now as shown. `apply_local` sets shown to the tree after its edit, so local edits never come back as patches.

- [ ] Step 1: Tests: `no_change_no_patches`, `attr_change`, `new_element_is_child_new`, `removed_element_absent_from_children`, `move_shows_keep_in_new_parent`, `local_edit_not_echoed`, `queued_remote_attr_does_not_clobber_local` (remote sets `transform` on X, then a local live op sets X's `transform` before `take_patches`: no `Attr` patch for X's `transform`).
- [ ] Step 2: FAIL, implement, PASS. Commit `Remote changes as patches, without echo`.

### Task 4: Follow, status and the bar's controls

**Files:**
- Create: `rust/src/live.rs`; Test: `rust/tests/live.rs` (FakeLink over `xtxp_wire::fake_host::FakeHost`, as in xtxp-android `rust/tests/session_sync.rs`)

**Interfaces:**
- Produces: `Bridge::start_follow(&self, on_change: Box<dyn Fn() + Send + Sync>)` spawns one thread running `xtxp_mobile::follow::follow_over` against the first remote; on error waits 1 s, doubling to 30 s, and retries until `stop_follow`; while paused it idles. `Bridge::stop_follow(&self)` joins it. `Bridge::status(&self) -> Status { paused: bool, connected: bool, pending: Vec<String>, remotes: Vec<RemoteView { address, connected: bool, last_error: Option<String> }> }` (serde). `set_paused(bool)`, `merge_now() -> Result<(), XtxpError>` (one forced `sync_over` with the Android seed rule), `add_remote(&str)`, `remove_remote(&str)`. A test-only `Bridge::start_follow_with(connect, on_change)`.
- [ ] Step 1: Tests: `two_bridges_see_each_others_edits`, `paused_bridge_sends_nothing_until_merge`, `follow_reconnects_after_drop` (link fails once: status.connected false, then true, pending edit delivered), `empty_session_filled_by_merge_now`.
- [ ] Step 2: FAIL, implement, PASS. Commit `Follow live with reconnect; status and controls`.

### Task 5: C interface

**Files:**
- Create: `rust/src/ffi.rs`, `src/xtxp/xtxp-core.h`, `rust/tests/c/smoke.c`, `rust/tests/c_smoke.rs` (builds smoke.c with `cc` crate as a dev step and runs it)
- Modify: `rust/Cargo.toml` (`crate-type = ["staticlib", "rlib"]`)

**Interfaces:**
- Produces (all strings UTF-8, returned strings freed with `xtxp_string_free`, JSON = the serde forms above; on failure functions return NULL or -1 and set `*err` to an owned message):
  `XtxpBridge *xtxp_open(const char *dir, const char *address, char **err)`; `void xtxp_close(XtxpBridge *)`;
  `char *xtxp_snapshot(XtxpBridge *)`; `char *xtxp_apply_local(XtxpBridge *, const char *ops_json, const char *summary, int live, char **err)` (returns JSON array of new keys);
  `char *xtxp_take_patches(XtxpBridge *)`; `int xtxp_start_follow(XtxpBridge *, void (*on_change)(void *), void *user)`; `void xtxp_stop_follow(XtxpBridge *)`;
  `char *xtxp_status(XtxpBridge *)`; `int xtxp_set_paused(XtxpBridge *, int)`; `int xtxp_merge_now(XtxpBridge *, char **err)`; `int xtxp_add_remote(XtxpBridge *, const char *)`; `int xtxp_remove_remote(XtxpBridge *, const char *)`; `int xtxp_flush(XtxpBridge *)`; `void xtxp_string_free(char *)`.
- [ ] Step 1: smoke.c opens a temp dir, `merge_now` is skipped; it seeds via `xtxp_apply_local` insert on an empty root… instead: test helper `xtxp_test_seed(XtxpBridge*, const char *svg)` behind feature `test-seed`; asserts snapshot non-empty, apply attr, take_patches returns `[]`.
- [ ] Step 2: FAIL, implement (catch_unwind at every boundary), PASS. Commit `C interface for Inkscape`.

### Task 6: Overlay build on Linux

**Files:**
- Create: `inkscape.pin` (`1.4.x fade672`), `scripts/fetch-inkscape.sh`, `scripts/apply.sh`, `scripts/build.sh`, `src/xtxp/CMakeLists.txt`, `patches/0001-build-add-xtxp-module.patch`

**Interfaces:**
- `scripts/fetch-inkscape.sh [dir]` clones the pin with submodules into `dir` (default `build/inkscape`). `scripts/apply.sh dir` rsyncs `src/xtxp/` into `dir/src/xtxp/`, `git apply`s `patches/*.patch` in order (idempotent: skips an already applied patch). `scripts/build.sh` = fetch, apply, `cargo build --release` in `rust/`, CMake configure with `-DXTXP_CORE_LIB=<path to libxtxp_inkscape_core.a>`, build `inkscape`.
- `src/xtxp/CMakeLists.txt` adds the module's sources to `inkscape_base` and links `XTXP_CORE_LIB` plus `dl pthread` (Linux) or `-framework Security -framework CoreFoundation` (macOS).
- [ ] Step 1: Install Inkscape's Linux build deps (`apt-get build-dep`-equivalent list from Inkscape's CI `buildtools/`), run `scripts/build.sh`; expect `build/inkscape/build/bin/inkscape --version` prints `Inkscape 1.4`.
- [ ] Step 2: Commit `Overlay build: fetch, patch and build Inkscape with the xtxp module`.

### Task 7: Node map, loader and observer (Inkboard's tracker and document)

**Files:**
- Create: `src/xtxp/node-map.h/.cpp`, `src/xtxp/loader.h/.cpp`, `src/xtxp/observer.h/.cpp`, `src/xtxp/filter.h/.cpp`, `src/xtxp/tests/xtxp-observer-test.cpp`, `patches/0002-tests-xtxp.patch` (registers the test in `testfiles/CMakeLists.txt`)

**Interfaces:**
- `class NodeMap { void put(XML::Node*, std::string key); std::string const *key(XML::Node const*) const; XML::Node *node(std::string const&) const; void forget_subtree(XML::Node*); }`
- `std::unique_ptr<SPDocument> load_marked(std::string const &svg, NodeMap &map)`: parses, maps every element with `data-xtxp-node`, removes that attribute.
- `struct OpSink { virtual std::vector<std::string> apply(std::string const &ops_json, std::string const &summary, bool live) = 0; }`
- `class Observer : public XML::NodeObserver { Observer(NodeMap&, OpSink&); void attach(XML::Node *root); void detach(); struct Mute { … }; /* RAII, nests */ }`: child added → `insert` with the subtree serialised (`sp_repr_write_buf`-style, unmapped) and maps the returned keys onto the new subtree in document order; removed → `remove`; order changed → `move`; content changed on a text child → `text`; attribute changed → `attr`. `index` = count of mapped element siblings plus text siblings before the node. Summaries like Android's: `"Changed transform on path12"`.
- `bool synced_element(XML::Node const&)`, `bool synced_attr(char const *name)` per Global Constraints.
- [ ] Step 1: gtest cases with a recording `OpSink`: `load_maps_and_strips_keys`, `attr_change_sends_attr`, `new_rect_sends_insert_and_maps_keys`, `index_counts_only_mapped_siblings`, `muted_changes_send_nothing`, `ignores_inkscape_bookkeeping` (set `inkscape:version`, edit namedview: no ops), `undo_of_local_edit_is_sent` (DocumentUndo::done then undo: an `attr` op restoring the old value).
- [ ] Step 2: Build `test_xtxp_observer`, run via `ctest -R xtxp`, FAIL → implement → PASS. Commit `Observer and node map, ported from Inkboard`.

### Task 8: Applying remote patches

**Files:**
- Create: `src/xtxp/applier.h/.cpp`; Modify `src/xtxp/tests/xtxp-observer-test.cpp` (add cases)

**Interfaces:**
- `void apply_patches(SPDocument &doc, NodeMap &map, Observer &obs, std::string const &patches_json)`: inside `Observer::Mute` and `DocumentUndo::ScopedInsensitive`; `Children` patches reconcile the child list (Keep = move the mapped node here, wherever it is; New = parse marked xml, map, strip; Text = reuse or create a text node); nodes detached and never kept are deleted and forgotten at the end; then `Attr` patches. Unsynced children (namedview) keep their place relative to their next synced sibling.
- [ ] Step 1: gtests: `children_patch_inserts_and_orders`, `cross_parent_move_keeps_node`, `removed_node_is_deleted_and_forgotten`, `remote_edit_not_undoable`, `namedview_survives_children_patch`.
- [ ] Step 2: FAIL → implement → PASS. Commit `Apply remote changes, outside undo`.

### Task 9: Streaming drags

**Files:**
- Create: `src/xtxp/live.h/.cpp`; `patches/0003-stream-drags.patch` (hooks in `src/seltrans.cpp` `SelTrans::transform` after the item loop, and `src/ui/tool/path-manipulator.cpp` `_setGeometry` for plain `SPPath`)

**Interfaces:**
- `namespace Inkscape::Xtxp { void live_attr(XML::Node *node, char const *name, std::string const &value); }` no-op unless the node's document has a session. `class Throttle { Throttle(std::function<int64_t()> now_ms); bool due(XML::Node const*, std::string const &name); }` 50 ms window per pair.
- SelTrans hook: for each item, `live_attr(item.getRepr(), "transform", sp_svg_transform_write(item.transform))`. Node tool hook: `live_attr(path->getRepr(), "d", sp_svg_write_path(_spcurve.get_pathvector()))`.
- [ ] Step 1: gtest `throttle_lets_one_through_per_50ms` with an injected clock; build; PASS. Commit `Stream drags while they happen`.

### Task 10: Session, open action and the `< + >` bar

**Files:**
- Create: `src/xtxp/session.h/.cpp`, `src/xtxp/bar.h/.cpp`, `src/xtxp/open-dialog.h/.cpp`, `src/xtxp/actions.cpp`; `patches/0004-ui-open-and-bar.patch` (File menu item in `share/ui/menus.ui`, action registration in `src/inkscape-application.cpp`, bar packed at the top of `SPDesktopWidget`'s canvas column)

**Interfaces:**
- `class Session : public OpSink { static Session *for_document(SPDocument*); static void open(InkscapeApplication&, std::string const &address); … }`: `open` creates the bridge (session dir per Global Constraints), runs `xtxp_merge_now` on a worker thread when the snapshot is empty (window shows "Loading…"), loads with `load_marked`, attaches the observer, opens the window, starts follow; the follow callback triggers a `Glib::Dispatcher` that calls `take_patches` and `apply_patches` and refreshes the bar from `xtxp_status`.
- Action `app.xtxp-open` (File > Open XTXP Document…): dialog with one entry, default `DEFAULT_REMOTE`.
- `class Bar : public Gtk::Box`: three equal buttons. `<` toggles pause; while paused its label is `⏸` and a popover lists `status.pending`. `+` calls `merge_now` off the main thread. `>` popover lists remotes with a connected dot, an entry to add, and a remove button per row.
- [ ] Step 1: Build; manual check on Linux under Xvfb against a local host (`xtxp-serve` from xtxp-rs, `scripts/try-it.sh` there): open `localhost:8080/logo`, draw a rect, see it in the browser page; move an element in the page, see it move in Inkscape; Ctrl+Z in Inkscape leaves the remote move. Commit `Open XTXP documents, with the < + > bar`.

### Task 11: macOS build and demo notes

**Files:**
- Create: `scripts/build-mac.sh`, update `README.md` (Demo section)
- [ ] Step 1: `build-mac.sh` installs Homebrew deps (Inkscape's documented macOS list), installs rustup if missing (Homebrew Rust lacks rustup), runs `build.sh`, produces `build/inkscape/build/bin/inkscape`. Verified by David on his Mac. Commit `macOS build script and demo notes`.
