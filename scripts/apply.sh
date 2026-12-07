#!/bin/sh
# Puts the xtxp module into an Inkscape tree and applies the hook patches.
# Safe to run again: a patch already applied is skipped.
# Usage: scripts/apply.sh [dir]   (default build/inkscape)
set -eu
here=$(cd "$(dirname "$0")/.." && pwd)
dir=${1:-"$here/build/inkscape"}
mkdir -p "$dir/src/xtxp"
cp "$here"/src/xtxp/*.h "$here"/src/xtxp/*.cpp "$here"/src/xtxp/CMakeLists.txt "$dir/src/xtxp/"
cp "$here"/src/xtxp/tests/xtxp-test.cpp "$dir/testfiles/src/xtxp-test.cpp"
cd "$dir"
for p in "$here"/patches/*.patch; do
    if git apply --check "$p" 2>/dev/null; then
        git apply "$p"
        echo "applied $(basename "$p")"
    elif git apply --check --reverse "$p" 2>/dev/null; then
        echo "already applied $(basename "$p")"
    else
        echo "does not apply: $(basename "$p")" >&2
        exit 1
    fi
done
