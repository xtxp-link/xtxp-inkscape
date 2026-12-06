#!/bin/sh
# Builds the static library and runs a C program against it through the header.
set -eu
cd "$(dirname "$0")"
cargo build --release
out=$(mktemp -d)
libs="-lpthread -ldl -lm"
[ "$(uname)" = Darwin ] && libs="-framework Security -framework CoreFoundation"
cc -o "$out/smoke" tests/c/smoke.c target/release/libxtxp_inkscape_core.a $libs
"$out/smoke" "$out/session"
