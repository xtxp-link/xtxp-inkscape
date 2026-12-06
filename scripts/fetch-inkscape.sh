#!/bin/sh
# Fetches Inkscape at the pinned commit, with the submodules it builds with.
# Usage: scripts/fetch-inkscape.sh [dir]   (default build/inkscape)
set -eu
here=$(cd "$(dirname "$0")/.." && pwd)
dir=${1:-"$here/build/inkscape"}
read -r branch commit < "$here/inkscape.pin"
if [ ! -d "$dir/.git" ]; then
    git clone --depth 1 --branch "$branch" https://gitlab.com/inkscape/inkscape.git "$dir"
fi
cd "$dir"
if [ "$(git rev-parse HEAD)" != "$commit" ]; then
    git fetch --depth 1 origin "$commit"
    git checkout -q "$commit"
fi
git submodule update --init --depth 1 \
    src/3rdparty/2geom src/3rdparty/libcroco src/3rdparty/libdepixelize src/3rdparty/libuemf \
    share/extensions share/themes
