#!/usr/bin/env bash
# Builds libmpv and FFmpeg for Android with the buildscripts of mpv-android (research.md R-14),
# with every source pinned, and copies the shared libraries to platform/android/libmpv/jniLibs.
#
# Usage: ANDROID_NDK_HOME=... build-libmpv.sh [x86_64] [arm64-v8a]
# Needs git, wget, make, python3-venv, ninja, nasm, gperf, pkg-config, autoconf and libtool.
set -euo pipefail

mpv_android_commit=2353421a51399e751780e90ef594dd72f781ef26
dav1d_tag=1.5.4
libass_tag=0.17.5
libplacebo_tag=v7.387.0
mpv_tag=v0.42.0
meson_version=1.11.0

root="$(cd "$(dirname "$0")/.." && pwd)"
work="$root/libmpv"
src="$work/mpv-android"
: "${ANDROID_NDK_HOME:?set ANDROID_NDK_HOME to an NDK}"
abis=("$@")
# armeabi-v7a (32-bit ARM) can be asked for but is not built by default: Skia, the renderer of
# the UI on Android, has no prebuilt binaries for it.
[ ${#abis[@]} -gt 0 ] || abis=(x86_64 arm64-v8a)

# fontconfig needs a newer Meson than some distributions ship: keep our own.
if [ ! -x "$work/venv/bin/meson" ]; then
  python3 -m venv "$work/venv"
  "$work/venv/bin/pip" install -q "meson==$meson_version"
fi
PATH="$work/venv/bin:$PATH"

if [ ! -d "$src/.git" ]; then
  git init -q "$src"
  git -C "$src" remote add origin https://github.com/mpv-android/mpv-android.git
  git -C "$src" fetch -q --depth 1 origin "$mpv_android_commit"
  git -C "$src" checkout -q FETCH_HEAD
fi
scripts="$src/buildscripts"

# Sources that the buildscripts would take from their default branch.
clone() {
  local dir="$scripts/deps/$1"
  [ -d "$dir" ] || git clone -q --depth 1 --recurse-submodules --shallow-submodules -b "$2" "$3" "$dir"
}
mkdir -p "$scripts/deps"
clone dav1d "$dav1d_tag" https://code.videolan.org/videolan/dav1d.git
clone libass "$libass_tag" https://github.com/libass/libass.git
clone libplacebo "$libplacebo_tag" https://github.com/haasn/libplacebo.git
clone mpv "$mpv_tag" https://github.com/mpv-player/mpv.git
(cd "$scripts" && IN_CI=1 ./include/download-deps.sh)

# The NDK to use, under the name the buildscripts expect.
ndk_name="$(. "$scripts/include/depinfo.sh" && echo "$v_ndk")"
mkdir -p "$scripts/sdk"
ln -sfn "$ANDROID_NDK_HOME" "$scripts/sdk/android-ndk-$ndk_name"

for abi in "${abis[@]}"; do
  case "$abi" in
    x86_64) arch=x86_64 triple=x86_64-linux-android ;;
    arm64-v8a) arch=arm64 triple=aarch64-linux-android ;;
    armeabi-v7a) arch=armv7l triple=arm-linux-androideabi ;;
    *) echo "unknown ABI $abi" >&2; exit 1 ;;
  esac
  (cd "$scripts" && ./buildall.sh --arch "$arch" mpv)
  out="$work/jniLibs/$abi"
  rm -rf "$out"
  mkdir -p "$out"
  cp -L "$scripts/prefix/$arch"/lib/lib{mpv,avcodec,avdevice,avfilter,avformat,avutil,swresample,swscale}.so "$out/"
  cp "$ANDROID_NDK_HOME"/toolchains/llvm/prebuilt/*/sysroot/usr/lib/"$triple"/libc++_shared.so "$out/"
  echo "libraries for $abi in $out"
done
