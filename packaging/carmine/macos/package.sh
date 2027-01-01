#!/usr/bin/env bash
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/../../.." && pwd)"
cd "$root"
version="$(awk '/^\[workspace.package\]/{found=1;next} /^\[/{found=0} found && /^version = /{gsub(/"/, "", $3);print $3;exit}' Cargo.toml)"
arch="$(uname -m)"
case "$arch" in arm64|x86_64) ;; *) echo "Unsupported macOS architecture: $arch" >&2; exit 2 ;; esac
export MACOSX_DEPLOYMENT_TARGET=11.0
cargo build --release --locked -p pdfcraft --bin carmine
if [ ! -f assets/models/text-detection.rten ]; then cargo xtask models; fi
printf '%s\n' \
  'f15cfb56bd02c4bf478a20343986504a1f01e1665c2b3a0ad66340f054b1b5ca  assets/models/text-detection.rten' \
  'e484866d4cce403175bd8d00b128feb08ab42e208de30e42cd9889d8f1735a6e  assets/models/text-recognition.rten' \
  | shasum -a 256 --check --status
work="$root/dist/carmine-macos-work"
app="$work/Carmine.app"
mkdir -p dist/release
rm -rf "$work"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources/models" "$app/Contents/Resources/fonts" "$app/Contents/Resources/licenses"
install -m755 target/release/carmine "$app/Contents/MacOS/carmine"
cp assets/models/*.rten "$app/Contents/Resources/models/"
cp assets/fonts/*.ttf "$app/Contents/Resources/fonts/"
cp assets/fonts/OFL-*.txt assets/models/*.LICENCE.txt LICENSE-MIT LICENSE-APACHE NOTICE ATTRIBUTION.md ATTRIBUTION.toml assets/brand/LICENSE-K-CORP.txt "$app/Contents/Resources/licenses/"
if [ -n "${CRAFT_FONTS_DIR:-}" ]; then
  for file in "$CRAFT_FONTS_DIR"/fonts/*/OFL.txt; do
    [ -f "$file" ] || continue
    cp "$file" "$app/Contents/Resources/licenses/OFL-$(basename "$(dirname "$file")").txt"
  done
fi
cp assets/icons/LICENSE-lucide.txt vendor/hayro-interpret/assets/LICENSE_FOXIT vendor/hayro-interpret/assets/CGATS_LICENSE.txt vendor/wgpu-hal/LICENSE.MIT vendor/wgpu-hal/LICENSE.APACHE "$app/Contents/Resources/licenses/"
for file in LICENSE-MIT LICENSE-APACHE NOTICE FORK.md; do
  cp "vendor/carmine-docconv/$file" "$app/Contents/Resources/licenses/carmine-docconv-$file"
done

iconset="$work/Carmine.iconset"
mkdir -p "$iconset"
for size in 16 32 128 256 512; do
  sips -z "$size" "$size" assets/app-icon/carmine-1024.png --out "$iconset/icon_${size}x${size}.png" >/dev/null
  twice=$((size * 2))
  sips -z "$twice" "$twice" assets/app-icon/carmine-1024.png --out "$iconset/icon_${size}x${size}@2x.png" >/dev/null
done
iconutil -c icns "$iconset" -o "$app/Contents/Resources/Carmine.icns"
cat >"$app/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>CFBundleName</key><string>Carmine</string>
<key>CFBundleDisplayName</key><string>Carmine</string>
<key>CFBundleIdentifier</key><string>local.carmine.app</string>
<key>CFBundleExecutable</key><string>carmine</string>
<key>CFBundleIconFile</key><string>Carmine.icns</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>CFBundleShortVersionString</key><string>$version</string>
<key>CFBundleVersion</key><string>$version</string>
<key>LSMinimumSystemVersion</key><string>11.0</string>
<key>NSHighResolutionCapable</key><true/>
<key>CFBundleDocumentTypes</key><array><dict>
  <key>CFBundleTypeName</key><string>PDF document</string>
  <key>CFBundleTypeRole</key><string>Editor</string>
  <key>LSHandlerRank</key><string>Alternate</string>
  <key>LSItemContentTypes</key><array><string>com.adobe.pdf</string></array>
</dict></array>
</dict></plist>
PLIST
plutil -lint "$app/Contents/Info.plist"
identity="${MACOS_SIGN_IDENTITY:--}"
codesign --force --options runtime --sign "$identity" "$app/Contents/MacOS/carmine"
codesign --force --options runtime --sign "$identity" "$app"
codesign --verify --strict --deep "$app"
zip="$root/dist/release/Carmine-$version-macos-$arch.zip"
ditto -c -k --keepParent "$app" "$zip"
if [ "$identity" != '-' ] && [ -n "${APPLE_ID:-}" ] && [ -n "${APPLE_PASSWORD:-}" ] && [ -n "${APPLE_TEAM_ID:-}" ]; then
  xcrun notarytool submit "$zip" --apple-id "$APPLE_ID" --password "$APPLE_PASSWORD" --team-id "$APPLE_TEAM_ID" --wait
  xcrun stapler staple "$app"
  ditto -c -k --keepParent "$app" "$zip"
fi
stage="$work/dmg"
mkdir -p "$stage"
ditto "$app" "$stage/Carmine.app"
ln -s /Applications "$stage/Applications"
hdiutil makehybrid -hfs -hfs-volume-name "Carmine $version" -o "$work/raw.dmg" "$stage"
dmg="$root/dist/release/Carmine-$version-macos-$arch.dmg"
hdiutil convert "$work/raw.dmg" -format UDZO -imagekey zlib-level=9 -o "$dmg"
if [ "$identity" != '-' ] && [ -n "${APPLE_ID:-}" ] && [ -n "${APPLE_PASSWORD:-}" ] && [ -n "${APPLE_TEAM_ID:-}" ]; then
  codesign --force --sign "$identity" "$dmg"
  xcrun notarytool submit "$dmg" --apple-id "$APPLE_ID" --password "$APPLE_PASSWORD" --team-id "$APPLE_TEAM_ID" --wait
  xcrun stapler staple "$dmg"
fi
"$app/Contents/MacOS/carmine" --version
printf 'Built %s and %s\n' "$zip" "$dmg"
