Inkboard XTXP edition (alpha)
=============================

Inkscape 1.4 as a live XTXP client: edits you make are sent as you make
them, including while you drag, and edits from others appear in your
drawing. The bar at the bottom of each XTXP window is the same < + > bar
as the Android app: < pauses (your edits wait as pending), + merges now,
> lists the remotes you sync with.

Start it
  ./inkboard                         then File > Open XTXP Document...
  ./inkboard https://HOST/d/DOC@main open a document straight away

Try it locally without a server: build the repo's examples
(rust/examples/host.rs and peer.rs) and open http://127.0.0.1:8090/logo@main.

This alpha is not self-contained. It uses the system's GTK libraries:
  Linux (Ubuntu 24.04 or similar):
    sudo apt install libgtkmm-3.0-1t64 libgc1 libgsl27 libdouble-conversion3 \
      libpotrace0 libpoppler-glib8t64 libboost-filesystem1.83.0 libxslt1.1 libepoxy0 liblcms2-2 libreadline8t64 libgomp1
  macOS (Apple silicon, Homebrew):
    brew install boost bdw-gc double-conversion gsl gtkmm3 gspell harfbuzz lcms2 \
      libxslt libxml2 potrace readline adwaita-icon-theme cairomm@1.14 pangomm@2.46 \
      libsigc++@2 glibmm@2.66 atkmm@2.28 libepoxy
    The macOS download is a signed, notarized .dmg: drag Inkboard XTXP to
    Applications. To open a document straight away from Terminal:
      "/Applications/Inkboard XTXP.app/Contents/MacOS/inkscape" --with-gui \
        --actions=xtxp-open-address:https://HOST/d/DOC@main
    PDF import is off in the macOS build.

Source, issues and licence (GPL-2.0-or-later): https://github.com/xtxp-link/xtxp-inkscape
