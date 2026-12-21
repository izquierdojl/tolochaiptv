#!/usr/bin/env bash
# Builds the .deb on the Debian release it is meant for (libmpv >= 0.38: trixie or later).
# Needs the build dependencies of README.md and dpkg-dev.
set -euo pipefail

root="$(cd "$(dirname "$0")/../../.." && pwd)"
out="${OUT_DIR:-$root/target/deb}"
id=io.github.izquierdojl.TolochaIPTV
version="$(sed -n 's/^version = "\(.*\)"/\1/p' "$root/Cargo.toml" | head -n1)"
arch="$(dpkg --print-architecture)"

(cd "$root" && cargo build --release --locked -p tolocha-app)

pkg="$out/pkg"
rm -rf "$pkg"
install -Dm755 "$root/target/release/tolochaiptv" "$pkg/usr/bin/tolochaiptv"
install -Dm644 "$root/platform/linux/$id.desktop" "$pkg/usr/share/applications/$id.desktop"
install -Dm644 "$root/platform/linux/$id.metainfo.xml" "$pkg/usr/share/metainfo/$id.metainfo.xml"
install -Dm644 "$root/assets/branding/emblem.svg" "$pkg/usr/share/icons/hicolor/scalable/apps/$id.svg"
install -Dm644 "$root/LICENSE" "$pkg/usr/share/doc/tolochaiptv/copyright"

# Linked libraries are read from the binary; the ones loaded at run time are listed by hand.
mkdir -p "$out/shlibs/debian"
printf 'Source: tolochaiptv\n' >"$out/shlibs/debian/control"
linked="$(cd "$out/shlibs" && dpkg-shlibdeps -O "$pkg/usr/bin/tolochaiptv" | sed -n 's/^shlibs:Depends=//p')"
loaded="libmpv2 (>= 0.38), libegl1, libgl1, libwayland-client0, libwayland-cursor0, libwayland-egl1, \
libx11-6, libx11-xcb1, libxcursor1, libxi6, libxkbcommon-x11-0, libxkbcommon0, libxrandr2"

mkdir -p "$pkg/DEBIAN"
cat >"$pkg/DEBIAN/control" <<CONTROL
Package: tolochaiptv
Version: $version
Architecture: $arch
Maintainer: izquierdojl <izquierdojl@users.noreply.github.com>
Section: video
Priority: optional
Homepage: https://github.com/izquierdojl/tolochaiptv
Installed-Size: $(du -sk "$pkg/usr" | cut -f1)
Depends: $linked, $loaded
Description: lightweight IPTV player
 Plays the channels of your M3U playlists. It includes no channels or playlists.
CONTROL

deb="$out/tolochaiptv_${version}_${arch}.deb"
dpkg-deb --root-owner-group --build "$pkg" "$deb"
echo "$deb"
