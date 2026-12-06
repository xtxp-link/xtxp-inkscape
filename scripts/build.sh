#!/bin/sh
# Builds Inkscape with Inkboard XTXP edition: the Rust muppet, then Inkscape.
# Usage: scripts/build.sh [inkscape-dir]   (default build/inkscape)
# Result: <inkscape-dir>/build/bin/inkscape
set -eu
here=$(cd "$(dirname "$0")/.." && pwd)
dir=${1:-"$here/build/inkscape"}
"$here/scripts/fetch-inkscape.sh" "$dir"
"$here/scripts/apply.sh" "$dir"
(cd "$here/rust" && cargo build --release)
lib="$here/rust/target/release/libxtxp_inkscape_core.a"
generator=""
command -v ninja >/dev/null && generator="-GNinja"
cmake -S "$dir" -B "$dir/build" $generator \
    -DCMAKE_BUILD_TYPE=Release \
    -DXTXP_CORE_LIB="$lib" \
    -DWITH_NLS=OFF -DWITH_IMAGE_MAGICK=OFF -DWITH_GRAPHICS_MAGICK=OFF \
    -DWITH_LIBCDR=OFF -DWITH_LIBVISIO=OFF -DWITH_LIBWPG=OFF -DWITH_GSPELL=OFF \
    ${XTXP_CMAKE_ARGS:-}
cmake --build "$dir/build" --target inkscape ${XTXP_BUILD_ARGS:-}
echo "Built: $dir/build/bin/inkscape"
