#!/usr/bin/env bash
# Builds the APK. libmpv must be built first with build-libmpv.sh.
#
# Usage: ANDROID_HOME=... ANDROID_NDK_HOME=... build-apk.sh [--release] [x86_64] [arm64-v8a]
# Needs cargo-ndk and a JDK 17 or later.
#
# --release builds the signed release APK when the signing key is in the environment
# (TOLOCHA_KEYSTORE, TOLOCHA_KEYSTORE_PASSWORD, TOLOCHA_KEY_ALIAS and TOLOCHA_KEY_PASSWORD);
# without all four it builds the debug APK instead and says so. The variables are never printed.
# The last line of the output is the path of the APK.
set -euo pipefail

android="$(cd "$(dirname "$0")/.." && pwd)"
root="$(cd "$android/../.." && pwd)"
: "${ANDROID_NDK_HOME:?set ANDROID_NDK_HOME to an NDK}"
: "${ANDROID_HOME:?set ANDROID_HOME to the Android SDK}"
# The platform Slint compiles its Java helper against: the one the app targets, not the minimum
# API level that cargo-ndk announces.
export ANDROID_JAR="$ANDROID_HOME/platforms/android-36/android.jar"
release=0
abis=()
for arg in "$@"; do
  if [ "$arg" = "--release" ]; then release=1; else abis+=("$arg"); fi
done
# armeabi-v7a (32-bit ARM) can be asked for but is not built by default: Skia, the renderer of
# the UI on Android, has no prebuilt binaries for it.
[ ${#abis[@]} -gt 0 ] || abis=(x86_64 arm64-v8a)

rm -rf "$android/app/src/main/jniLibs"
for abi in "${abis[@]}"; do
  case "$abi" in
    x86_64) triple=x86_64-linux-android ;;
    arm64-v8a) triple=aarch64-linux-android ;;
    armeabi-v7a) triple=armv7-linux-androideabi ;;
    *) echo "unknown ABI $abi" >&2; exit 1 ;;
  esac
  libs="$android/libmpv/jniLibs/$abi"
  [ -f "$libs/libmpv.so" ] || { echo "no libmpv for $abi: run build-libmpv.sh" >&2; exit 1; }
  (cd "$root" && RUSTFLAGS="-L native=$libs -C link-arg=-Wl,-z,max-page-size=16384" \
    cargo ndk -t "$abi" --platform 26 rustc --release --locked -p tolocha-app --lib \
    --crate-type cdylib)
  out="$android/app/src/main/jniLibs/$abi"
  mkdir -p "$out"
  cp "$libs"/*.so "$root/target/$triple/release/libtolocha_app.so" "$out/"
  # Without debug symbols the libraries weigh about half.
  "$ANDROID_NDK_HOME"/toolchains/llvm/prebuilt/*/bin/llvm-strip --strip-unneeded "$out"/*.so
  # The C++ runtime of the NDK that linked the app: the prebuilt Skia needs a recent one (r30).
  sysroot_triple="${triple/armv7-linux-androideabi/arm-linux-androideabi}"
  cp "$ANDROID_NDK_HOME"/toolchains/llvm/prebuilt/*/sysroot/usr/lib/"$sysroot_triple"/libc++_shared.so "$out/"
done

have_key=1
for name in TOLOCHA_KEYSTORE TOLOCHA_KEYSTORE_PASSWORD TOLOCHA_KEY_ALIAS TOLOCHA_KEY_PASSWORD; do
  [ -n "${!name:-}" ] || have_key=0
done
if [ "$release" = 1 ] && [ "$have_key" = 1 ]; then
  (cd "$android" && ./gradlew --no-daemon assembleRelease) >&2
  echo "$android/app/build/outputs/apk/release/app-release.apk"
else
  [ "$release" = 0 ] || echo "no signing key in the environment: building the debug APK" >&2
  (cd "$android" && ./gradlew --no-daemon assembleDebug) >&2
  echo "$android/app/build/outputs/apk/debug/app-debug.apk"
fi
