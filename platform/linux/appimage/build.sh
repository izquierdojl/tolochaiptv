#!/usr/bin/env bash
# Builds the AppImage (research.md R-15): libmpv and FFmpeg inside; GL, EGL, VA and NVIDIA
# libraries from the host, as they must match its driver.
#
# Run from anywhere on a Debian system with the build dependencies of README.md, plus curl and
# file. The AppImage runs on systems with a C library at least as new as the build machine's.
set -euo pipefail
# ldconfig lives here and is not in the PATH of every user.
PATH="$PATH:/usr/sbin:/sbin"

root="$(cd "$(dirname "$0")/../../.." && pwd)"
out="${OUT_DIR:-$root/target/appimage}"
id=io.github.izquierdojl.TolochaIPTV
version="$(sed -n 's/^version = "\(.*\)"/\1/p' "$root/Cargo.toml" | head -n1)"

linuxdeploy_tag=1-alpha-20251107-1
linuxdeploy_sha=c20cd71e3a4e3b80c3483cef793cda3f4e990aca14014d23c544ca3ce1270b4d

mkdir -p "$out/tools"
tool="$out/tools/linuxdeploy-$linuxdeploy_tag"
if [ ! -x "$tool" ]; then
  curl --proto '=https' --tlsv1.2 -fsSL -o "$tool.part" \
    "https://github.com/linuxdeploy/linuxdeploy/releases/download/$linuxdeploy_tag/linuxdeploy-x86_64.AppImage"
  echo "$linuxdeploy_sha  $tool.part" | sha256sum -c -
  chmod +x "$tool.part"
  mv "$tool.part" "$tool"
fi

(cd "$root" && cargo build --release --locked -p tolocha-app)

appdir="$out/AppDir"
rm -rf "$appdir"
install -Dm644 "$root/LICENSE" "$appdir/usr/share/licenses/$id/LICENSE"
install -Dm644 "$root/platform/linux/$id.metainfo.xml" "$appdir/usr/share/metainfo/$id.appdata.xml"
install -Dm644 "$root/assets/branding/emblem.svg" "$out/$id.svg"

export APPIMAGE_EXTRACT_AND_RUN=1
export OUTPUT="$out/TolochaIPTV-$version-x86_64.AppImage"
deploy=(
  "$tool" --appdir "$appdir"
  --executable "$root/target/release/tolochaiptv"
  --desktop-file "$root/platform/linux/$id.desktop"
  --icon-file "$out/$id.svg"
  --exclude-library 'libGL*' --exclude-library 'libEGL*' --exclude-library 'libGLX*'
  --exclude-library 'libGLdispatch*' --exclude-library 'libva*' --exclude-library 'libvdpau*'
  --exclude-library 'libnvidia*' --exclude-library 'libcuda*'
)
"${deploy[@]}"

# License texts of everything bundled (GPL: mpv, FFmpeg and the rest).
# Read once: piping into an awk that stops early would end the script with SIGPIPE.
libraries="$(ldconfig -p)"
for lib in "$appdir"/usr/lib/*.so*; do
  system="$(awk -v name="${lib##*/}" '$1 == name { print $NF; exit }' <<<"$libraries")"
  [ -n "$system" ] || continue
  package="$(dpkg -S "$(readlink -f "$system")" 2>/dev/null | head -n1 | cut -d: -f1)"
  if [ -n "$package" ] && [ -f "/usr/share/doc/$package/copyright" ]; then
    install -Dm644 "/usr/share/doc/$package/copyright" "$appdir/usr/share/doc/$package/copyright"
  fi
done

(cd "$out" && "${deploy[@]}" --output appimage)
echo "$OUTPUT"
