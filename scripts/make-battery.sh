#!/usr/bin/env bash
# Generates the test battery of specs/002-android-tv-hardening/quickstart.md section 1:
# five synthetic streams (no third-party content), bateria.m3u and huge_50k.m3u.
#
# Usage: scripts/make-battery.sh OUTPUT_DIR HOST_IP [PORT] [SECONDS]
#   OUTPUT_DIR must be a new or empty directory. Serve it afterwards with
#   `python3 -m http.server PORT` run from another directory (`-d OUTPUT_DIR`).
set -euo pipefail

out=${1:?usage: make-battery.sh OUTPUT_DIR HOST_IP [PORT] [SECONDS]}
host=${2:?usage: make-battery.sh OUTPUT_DIR HOST_IP [PORT] [SECONDS]}
port=${3:-8765}
secs=${4:-60}
root=$(cd "$(dirname "$0")/.." && pwd)

command -v ffmpeg >/dev/null || { echo "ffmpeg is needed" >&2; exit 1; }
mkdir -p "$out"
if [ -n "$(ls -A "$out")" ]; then
  echo "$out is not empty" >&2
  exit 1
fi

# size rate codec extra-args name format
make() {
  local size=$1 rate=$2 name=$3 fmt=$4
  shift 4
  ffmpeg -loglevel error -f lavfi -i "testsrc2=size=$size:rate=$rate" -f lavfi -i sine=f=440 \
    -t "$secs" "$@" -c:a aac -f "$fmt" "$out/$name"
}

make 1920x1080 50 b01_h264_1080p50.ts mpegts -c:v libx264 -preset veryfast
make 1920x1080 50 b02_hevc_1080p50.ts mpegts -c:v libx265 -preset veryfast
make 1920x1080 50 b03_hevc10_1080p50.ts mpegts -c:v libx265 -pix_fmt yuv420p10le -preset veryfast
make 1280x720 25 b04_h264_720p25.m3u8 hls -c:v libx264 -preset veryfast -hls_time 4 -hls_list_size 0
make 1920x1080 60 b05_h264_1080p60.ts mpegts -c:v libx264 -preset veryfast

{
  echo "#EXTM3U"
  for f in b01_h264_1080p50.ts b02_hevc_1080p50.ts b03_hevc10_1080p50.ts \
    b04_h264_720p25.m3u8 b05_h264_1080p60.ts; do
    echo "#EXTINF:-1 group-title=\"Bateria\",${f%.*}"
    echo "http://$host:$port/$f"
  done
} >"$out/bateria.m3u"

(cd "$root" && cargo run -q -p tolocha-core --example gen_fixture -- 50000) >"$out/huge_50k.m3u"
echo "Ready in $out. Serve it with: python3 -m http.server $port -d $out"
