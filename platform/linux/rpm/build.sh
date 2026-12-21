#!/usr/bin/env bash
# Builds the .rpm on the Fedora release it is meant for. Needs the build dependencies of
# README.md (mpv-devel) and rpm-build.
set -euo pipefail

root="$(cd "$(dirname "$0")/../../.." && pwd)"
out="${OUT_DIR:-$root/target/rpm}"
version="$(sed -n 's/^version = "\(.*\)"/\1/p' "$root/Cargo.toml" | head -n1)"

(cd "$root" && cargo build --release --locked -p tolocha-app)
rpmbuild -bb "$root/platform/linux/rpm/tolochaiptv.spec" \
  --define "_topdir $out" --define "root $root" --define "version $version"
find "$out/RPMS" -name '*.rpm'
