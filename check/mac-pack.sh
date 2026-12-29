#!/usr/bin/env bash
set -euo pipefail
here=$(cd "$(dirname "$0")/.." && pwd)
programs=$1 voice=$2 sherpa=$3 net=$4 out=$5
oldest=14.2
mkdir -p "$out"
out=$(cd "$out" && pwd)
stage=$out/stage
app=$stage/Petrunner.app
rm -rf "$stage" "$out"/*.zip
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
cp "$programs"/{petrunner,petrunner-window} "$voice" "$app/Contents/MacOS"
cp "$here"/{LICENSE,README.md,get-voices.sh} "$stage"
bash "$here/check/licences.sh" "$stage" aarch64-apple-darwin "$sherpa" "$net"
cp -R "$stage"/{LICENSE,NOTICE,licences} "$app/Contents/Resources"
version=$(cd "$here" && cargo metadata --format-version 1 --locked --no-deps | jq -r '.packages[] | select(.name == "petrunner") | .version')

icons=$out/petrunner.iconset
mkdir -p "$icons"
sips -s format png "$net/art/whale/chibi/whale-3.webp" --out "$out/icon.png" >/dev/null
sips --padToHeightWidth 1100 1100 "$out/icon.png" >/dev/null
for size in 16 32 128 256 512; do
  sips -z $size $size "$out/icon.png" --out "$icons/icon_${size}x$size.png" >/dev/null
  sips -z $((size * 2)) $((size * 2)) "$out/icon.png" --out "$icons/icon_${size}x$size@2x.png" >/dev/null
done
iconutil -c icns "$icons" -o "$app/Contents/Resources/petrunner.icns"

cat >"$app/Contents/Info.plist" <<END
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleIdentifier</key><string>io.github.venthezone.petrunner</string>
  <key>CFBundleName</key><string>Petrunner</string>
  <key>CFBundleExecutable</key><string>petrunner</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleInfoDictionaryVersion</key><string>6.0</string>
  <key>CFBundleShortVersionString</key><string>$version</string>
  <key>CFBundleVersion</key><string>$version</string>
  <key>CFBundleIconFile</key><string>petrunner</string>
  <key>LSMinimumSystemVersion</key><string>$oldest</string>
  <key>LSUIElement</key><true/>
  <key>NSHighResolutionCapable</key><true/>
  <key>NSMicrophoneUsageDescription</key><string>Petrunner listens while her microphone sign shows, and turns what you say into words on this Mac.</string>
</dict>
</plist>
END
plutil -lint "$app/Contents/Info.plist"

codesign --force --sign - "$app/Contents/MacOS/nr-voice" "$app/Contents/MacOS/petrunner-window"
codesign --force --sign - "$app"
codesign --verify --deep --strict --verbose=2 "$app"

name=petrunner-$version-aarch64-macos.zip
ditto -c -k --norsrc --noextattr "$stage" "$out/$name"
(cd "$out" && shasum -a 256 "$name" | tee "$name.sha256")
