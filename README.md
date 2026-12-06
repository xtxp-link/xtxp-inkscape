# Inkboard XTXP edition

Inkscape as a first-class XTXP client: draw normally, and every edit reaches
everyone else on the same live document (the browser page, the Android app,
the CLI) as it happens, drags included; their edits appear in Inkscape.

It's the heir of Inkboard, Inkscape's 2005–2008 Jabber whiteboard: the same
shape (an observer on the document's XML tree, a node tracker, change
messages, a session), speaking XTXP instead of XMPP.

Design: [Inkboard XTXP edition: design](https://claude.ai/artifact/X1MDLkyAx4fa5TRDnmXon7) ·
Plan: [docs/superpowers/plans/2026-12-06-inkboard-xtxp.md](docs/superpowers/plans/2026-12-06-inkboard-xtxp.md)

## How it's put together

This repository is an overlay on Inkscape 1.4, not a copy of it.

| Path | What |
| --- | --- |
| `inkscape.pin` | The Inkscape branch and commit it builds on |
| `src/xtxp/` | The module: `observer` (Inkboard's InkboardDocument), `node-map` (KeyNodeTable), `applier` (handleChange), `session` (SessionManager), `live` (streamed drags), `bar` (the `< + >` bar), `actions` |
| `patches/` | The few lines it needs in Inkscape: build, File menu, drag hooks in the select and node tools |
| `rust/` | The muppet: the Android app's session and live follow (`xtxp-mobile`), plus edits keyed by node, remote changes as patches, and a C interface (`src/xtxp/xtxp-core.h`) |
| `scripts/` | Fetch Inkscape, apply the overlay, build |

## Build

Linux (Debian/Ubuntu: Inkscape's usual build dependencies, plus Rust):

    scripts/build.sh            # → build/inkscape/build/bin/inkscape

macOS (Homebrew):

    scripts/build-mac.sh

## Use

File > Open XTXP Document… and give an address: `host/document@main`, or
the page URL `https://host/d/document/`. The default is the Worker's
`xtxp-logo`. Or from a terminal:

    inkscape --with-gui --actions="xtxp-open-address:xtxp-worker.campey.workers.dev/xtxp-logo@main"

The bar across the top is the Android app's:

- `<` pauses merging both ways (offline); while paused it shows ⏸ and the number of changes waiting, and lists them.
- `+` merges both ways now.
- `>` lists remotes with their connection dot; add or remove them.

Ctrl+Z undoes your own edits only; other people's edits are never in your undo history.

## Try it without the Worker

    cd rust
    cargo run --example host -- 8090                                # a host in memory
    cargo run --example peer -- http://127.0.0.1:8090/logo@main show  # seeds the sample drawing
    inkscape --with-gui --actions="xtxp-open-address:http://127.0.0.1:8090/logo@main"
    cargo run --example peer -- http://127.0.0.1:8090/logo@main set sun r 20   # watch the sun grow

## Tests

    cd rust && cargo test          # the muppet: edits, patches, live follow, reconnect
    rust/c-smoke.sh                # the C interface
    ctest -R xtxp                  # in the Inkscape build: observer, applier, throttle, muppet round trip

## License

The Inkscape module and patches are GPL-2.0-or-later, like Inkscape (see
LICENSE). The Rust muppet in `rust/` is MIT OR Apache-2.0, like the rest of
XTXP.
