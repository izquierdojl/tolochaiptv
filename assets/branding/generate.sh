#!/usr/bin/env bash
# Generates the Android launcher icon, the TV banner and the Windows icon from emblem.svg (needs ImageMagick).
set -euo pipefail

here="$(cd "$(dirname "$0")" && pwd)"
res="$here/../../platform/android/app/src/main/res"
mkdir -p "$res/mipmap-xxxhdpi" "$res/drawable-xhdpi"

convert -background none -density 1024 "$here/emblem.svg" -resize 192x192 \
  "$res/mipmap-xxxhdpi/ic_launcher.png"
convert -size 320x180 xc:'#0f1a14' \
  \( -background none -density 1024 "$here/emblem.svg" -resize 140x140 \) \
  -gravity center -composite "$res/drawable-xhdpi/banner.png"
convert -background none -density 1024 "$here/emblem.svg" \
  -define icon:auto-resize=256,64,48,32,16 "$here/../../platform/windows/tolochaiptv.ico"
