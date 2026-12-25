#!/bin/sh
# Packs a built binary as an app, which macOS needs for the icon and for the default browser setting.
# Usage: tools/macos.sh <binary> <Name.app>
set -e
icons="$(mktemp -d)/risha.iconset"
mkdir -p "$2/Contents/MacOS" "$2/Contents/Resources" "$icons"
cp "$1" "$2/Contents/MacOS/risha"
for size in 16 32 128 256; do
  sips -z "$size" "$size" assets/risha.png --out "$icons/icon_${size}x${size}.png"
done
iconutil -c icns "$icons" -o "$2/Contents/Resources/risha.icns"
cp tools/Info.plist "$2/Contents/Info.plist"
codesign --force --sign - "$2"
