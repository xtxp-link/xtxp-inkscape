#!/bin/sh
# Packages a built Inkboard XTXP edition into dist/<name>.tar.gz (Linux, macOS)
# or dist/<name>.zip (Windows, MSYS2). Run after scripts/build.sh.
# Usage: scripts/package.sh NAME [inkscape-dir]   (default build/inkscape)
set -eu
here=$(cd "$(dirname "$0")/.." && pwd)
name=$1
dir=${2:-"$here/build/inkscape"}
mkdir -p "$here/dist"
case "$(uname -s)" in
MINGW*|MSYS*)
    # Inkscape's own Windows install is self-contained and finds its files
    # next to the exe.
    cmake --build "$dir/build" --target install
    rm -rf "$here/dist/$name"
    cp -r "$dir/build/inkscape" "$here/dist/$name"
    cp "$here/scripts/dist/README-windows.txt" "$here/dist/$name/README-XTXP.txt"
    (cd "$here/dist" && rm -f "$name.zip" && zip -qr "$name.zip" "$name")
    echo "Packaged: dist/$name.zip"
    ;;
*)
    stage="$here/dist/stage"
    rm -rf "$stage" "$here/dist/$name"
    DESTDIR="$stage" cmake --build "$dir/build" --target install
    prefix=$(sed -n 's/^CMAKE_INSTALL_PREFIX:PATH=//p' "$dir/build/CMakeCache.txt")
    mv "$stage$prefix" "$here/dist/$name"
    rm -rf "$stage"
    cd "$here/dist/$name"
    rm -rf include lib/cmake lib/pkgconfig share/applications share/metainfo share/man
    cp "$here/scripts/dist/inkboard" ./inkboard
    cp "$here/scripts/dist/README.txt" ./README.txt
    chmod +x ./inkboard
    cd "$here/dist"
    tar czf "$name.tar.gz" "$name"
    echo "Packaged: dist/$name.tar.gz"
    ;;
esac
