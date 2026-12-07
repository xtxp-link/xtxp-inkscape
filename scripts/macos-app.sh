#!/bin/sh
# Turns the packaged macOS folder into "Inkboard XTXP.app" inside a .dmg, then
# signs and notarizes it when the Apple credentials are in the environment:
#   MACOS_CERT_P12 (base64 .p12 of a Developer ID Application certificate),
#   MACOS_CERT_PASSWORD, APPLE_TEAM_ID, and for notarizing ASC_KEY_ID,
#   ASC_ISSUER_ID, ASC_KEY_P8 (base64 .p8 App Store Connect API key).
# Without them it makes the same .dmg, unsigned (only ad-hoc signed).
# Usage: scripts/macos-app.sh FOLDER VERSION DMG-NAME [inkscape-dir]
#   FOLDER is dist/<name> from scripts/package.sh.
set -eu
here=$(cd "$(dirname "$0")/.." && pwd)
src=$1
version=$2
dmgname=$3
ink=${4:-"$here/build/inkscape"}
out="$here/dist/app"
app="$out/Inkboard XTXP.app"
rm -rf "$out"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"

# Layout: the binary in MacOS; share and lib in Resources, where Inkscape looks
# for its data when it runs from Contents/MacOS.
cp "$src/bin/inkscape" "$app/Contents/MacOS/inkscape"
cp -R "$src/share" "$src/lib" "$app/Contents/Resources/"
cp "$src/README.txt" "$app/Contents/Resources/"
cp "$ink/packaging/macos/res/Inkscape-Generic.icns" "$app/Contents/Resources/inkboard.icns"
install_name_tool -add_rpath "@executable_path/../Resources/lib/inkscape" "$app/Contents/MacOS/inkscape"
sed -e "s/@VERSION@/$version/g" "$here/scripts/dist/Info.plist" > "$app/Contents/Info.plist"

signing=0
if [ -n "${MACOS_CERT_P12:-}" ] && [ -n "${APPLE_TEAM_ID:-}" ]; then
    signing=1
    keychain="$RUNNER_TEMP/inkboard-signing.keychain-db"
    kcpass=$(openssl rand -hex 16)
    p12="$RUNNER_TEMP/cert.p12"
    printf '%s' "$MACOS_CERT_P12" | base64 --decode > "$p12"
    security create-keychain -p "$kcpass" "$keychain"
    security set-keychain-settings -lut 21600 "$keychain"
    security unlock-keychain -p "$kcpass" "$keychain"
    security import "$p12" -P "${MACOS_CERT_PASSWORD:-}" -A -t cert -f pkcs12 -k "$keychain"
    security set-key-partition-list -S apple-tool:,apple: -k "$kcpass" "$keychain" >/dev/null
    security list-keychains -d user -s "$keychain" $(security list-keychains -d user | tr -d '"')
    rm -f "$p12"
    identity=$(security find-identity -v -p codesigning "$keychain" |
        sed -n "s/.*\"\(Developer ID Application: .*($APPLE_TEAM_ID)\)\"/\1/p" | head -1)
    if [ -z "$identity" ]; then
        echo "No 'Developer ID Application' identity for team $APPLE_TEAM_ID in MACOS_CERT_P12" >&2
        security find-identity -v -p codesigning "$keychain" >&2
        exit 1
    fi
    echo "Signing as: $identity"
    sign() { codesign --force --timestamp --options runtime --sign "$identity" "$@"; }
    # Inside out: every library, then the app with its entitlements.
    find "$app/Contents/Resources" -type f \( -name '*.dylib' -o -name '*.so' \) | while read -r f; do
        sign "$f"
    done
    sign --entitlements "$here/scripts/dist/entitlements.plist" "$app"
    codesign --verify --strict --deep --verbose=2 "$app"
fi

if [ "$signing" = 0 ]; then
    # Adding the rpath voided the linker's ad-hoc signature; Apple silicon
    # won't run a binary without one.
    codesign --force --sign - "$app/Contents/MacOS/inkscape"
    codesign --force --sign - "$app"
fi

# The .dmg: the app and a link to /Applications.
stage="$out/dmg"
mkdir -p "$stage"
mv "$app" "$stage/"
ln -s /Applications "$stage/Applications"
dmg="$here/dist/$dmgname.dmg"
rm -f "$dmg"
hdiutil create -volname "Inkboard XTXP" -srcfolder "$stage" -fs HFS+ -format UDZO "$dmg"

if [ "$signing" = 1 ]; then
    codesign --force --timestamp --sign "$identity" "$dmg"
    if [ -n "${ASC_KEY_ID:-}" ] && [ -n "${ASC_ISSUER_ID:-}" ] && [ -n "${ASC_KEY_P8:-}" ]; then
        key="$RUNNER_TEMP/AuthKey_$ASC_KEY_ID.p8"
        printf '%s' "$ASC_KEY_P8" | base64 --decode > "$key"
        if ! xcrun notarytool submit "$dmg" --key "$key" --key-id "$ASC_KEY_ID" --issuer "$ASC_ISSUER_ID" \
            --wait --timeout 30m --output-format json > "$out/notary.json"; then
            cat "$out/notary.json" >&2
        fi
        cat "$out/notary.json"
        id=$(python3 -c "import json,sys; print(json.load(open(sys.argv[1])).get('id',''))" "$out/notary.json")
        status=$(python3 -c "import json,sys; print(json.load(open(sys.argv[1])).get('status',''))" "$out/notary.json")
        if [ "$status" != "Accepted" ]; then
            [ -n "$id" ] && xcrun notarytool log "$id" --key "$key" --key-id "$ASC_KEY_ID" --issuer "$ASC_ISSUER_ID" >&2
            rm -f "$key"
            echo "Notarization failed: $status" >&2
            exit 1
        fi
        rm -f "$key"
        xcrun stapler staple "$dmg"
        xcrun stapler validate "$dmg"
        spctl --assess --type open --context context:primary-signature --verbose=2 "$dmg"
    else
        echo "Signed but not notarized: the ASC_* secrets aren't set." >&2
    fi
    security delete-keychain "$keychain" || true
fi
echo "Made: $dmg"
