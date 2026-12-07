First alpha of Inkboard XTXP edition: Inkscape 1.4 as a live XTXP client.

**What works**
- Open an XTXP document (File > Open XTXP Document..., or `./inkboard https://HOST/d/DOC@main`).
- Edits stream both ways: what you change goes out as you make it, including while you drag an object or a path node; edits from others appear in your drawing.
- The `< + >` bar from the Android app: `<` pauses (your edits wait as pending), `+` merges now, `>` lists and edits your remotes.
- Remote edits stay out of your undo history; Ctrl+Z undoes your own edits.

**Downloads**
- `linux-x86_64.tar.gz`: unpack and run `./inkboard`. Needs the GTK 3 libraries of Ubuntu 24.04 or similar (see README.txt inside).
- `macos-arm64.dmg`: Apple silicon. Open it and drag Inkboard XTXP to Applications. Signed and notarized by Apple. Still needs the Homebrew libraries listed in README.txt (inside the app, under Contents/Resources). PDF import is off.
- `windows-x86_64.zip` (when present): self-contained; run `bin\inkscape.exe`. Not signed. PDF import is off.

**Known limits**
- An element someone else moves arrives as a new element, so your selection on it is dropped.
- No canvas outline for pending edits yet; the bar shows the count.
- Undo of others' edits from the Undo History panel is planned (#1).
