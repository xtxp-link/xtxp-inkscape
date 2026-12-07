#!/bin/sh
# macOS: installs what Inkscape 1.4 builds with from Homebrew, then runs build.sh.
# Result: build/inkscape/build/bin/inkscape (run it from a terminal; it uses XQuartz-free GTK3/Quartz).
set -eu
here=$(cd "$(dirname "$0")/.." && pwd)
command -v brew >/dev/null || { echo "Install Homebrew first: https://brew.sh" >&2; exit 1; }
brew install cmake ninja ccache pkg-config boost bdw-gc double-conversion gsl gtkmm3 gspell \
    harfbuzz lcms2 libxslt libxml2 potrace readline adwaita-icon-theme \
    cairomm@1.14 pangomm@2.46 libsigc++@2 glibmm@2.66 atkmm@2.28 libepoxy googletest
# PDF import is off: Homebrew's poppler is newer than Inkscape 1.4 builds against.
# The muppet needs rustup's toolchain (Homebrew's rust lacks rustup).
if ! command -v rustup >/dev/null; then
    curl https://sh.rustup.rs -sSf | sh -s -- -y --profile minimal
fi
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
export PKG_CONFIG_PATH="$(brew --prefix)/opt/libxml2/lib/pkgconfig:$(brew --prefix)/opt/libxslt/lib/pkgconfig:${PKG_CONFIG_PATH:-}"
XTXP_CMAKE_ARGS="-DCMAKE_PREFIX_PATH=$(brew --prefix) -DWITH_OPENMP=OFF -DENABLE_POPPLER=OFF -DENABLE_POPPLER_CAIRO=OFF ${XTXP_CMAKE_ARGS:-}" \
    "$here/scripts/build.sh" "$@"
