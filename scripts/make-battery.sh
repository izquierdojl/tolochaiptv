#!/usr/bin/env bash
# Generates the test battery of specs/002-android-tv-hardening/quickstart.md section 1 and of
# specs/003-player-controls/quickstart.md and of specs/004-video-files/quickstart.md: synthetic streams (no third-party content),
# bateria.m3u and huge_50k.m3u.
#
# Usage: scripts/make-battery.sh OUTPUT_DIR HOST_IP [PORT] [SECONDS]
#   OUTPUT_DIR must be a new or empty directory. Serve it afterwards with
#   `scripts/live-server.py OUTPUT_DIR --port PORT --duration SECONDS`.
#   Films and episodes go to OUTPUT_DIR/videos; serve them with
#   `scripts/file-server.py OUTPUT_DIR/videos --port VOD_PORT` (VOD_PORT, 8766 by default).
#   Set DVB_SOURCE to a recording with DVB subtitles to add that channel (FFmpeg cannot make
#   them from text).
set -euo pipefail

out=${1:?usage: make-battery.sh OUTPUT_DIR HOST_IP [PORT] [SECONDS]}
host=${2:?usage: make-battery.sh OUTPUT_DIR HOST_IP [PORT] [SECONDS]}
port=${3:-8765}
secs=${4:-60}
vod_port=${VOD_PORT:-8766}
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

# About 8 Mbit/s with Spanish (440 Hz) and English (880 Hz) audio. The noise keeps the encoder
# from going far below the rate.
ffmpeg -loglevel error -f lavfi -i testsrc2=size=1920x1080:rate=25 \
  -f lavfi -i sine=f=440 -f lavfi -i sine=f=880 -t "$secs" -map 0:v -map 1:a -map 2:a \
  -vf noise=alls=20:allf=t -c:v libx264 -preset ultrafast -b:v 7500k -minrate 7500k \
  -maxrate 7500k -bufsize 7500k -g 50 -c:a aac \
  -metadata:s:a:0 language=spa -metadata:s:a:1 language=eng \
  -f mpegts "$out/b06_h264_1080p25_8m_2audio.ts"

# Text subtitles: MPEG-TS cannot carry them, Matroska can.
{
  for ((i = 0; i < secs; i += 4)); do
    printf '%d\n00:%02d:%02d,000 --> 00:%02d:%02d,000\nSubtítulo de prueba, segundo %d: añ, ¿qué?\n\n' \
      $((i / 4 + 1)) $((i / 60)) $((i % 60)) $(((i + 3) / 60)) $(((i + 3) % 60)) "$i"
  done
} >"$out/subs.srt"
ffmpeg -loglevel error -f lavfi -i testsrc2=size=1280x720:rate=25 -f lavfi -i sine=f=440 \
  -i "$out/subs.srt" -t "$secs" -map 0:v -map 1:a -map 2:s -c:v libx264 -preset veryfast \
  -g 25 -c:a aac -c:s srt -metadata:s:s:0 language=spa -live 1 \
  -f matroska "$out/b07_h264_720p_textsubs.mkv"
rm "$out/subs.srt"

ffmpeg -loglevel error -f lavfi -i testsrc2=size=1280x720:rate=25 -t "$secs" \
  -c:v libx264 -preset veryfast -g 25 -f mpegts "$out/b08_h264_720p_noaudio.ts"

dvb=()
if [ -n "${DVB_SOURCE:-}" ]; then
  ffmpeg -loglevel error -i "$DVB_SOURCE" -t "$secs" -map 0:v:0 -map 0:a:0 -map 0:s -c copy \
    -f mpegts "$out/b09_dvbsubs.ts"
  dvb=(b09_dvbsubs.ts)
else
  echo "No DVB subtitle channel: set DVB_SOURCE to a recording that has them." >&2
fi

# Films and episodes: files with a beginning and an end. testsrc2 prints the time in the picture.
mkdir -p "$out/videos/hls"
source_1080=(-f lavfi -i testsrc2=size=1920x1080:rate=25 -f lavfi -i sine=f=440 -f lavfi -i sine=f=880)
source_720=(-f lavfi -i testsrc2=size=1280x720:rate=25 -f lavfi -i sine=f=440)
ffmpeg -loglevel error "${source_1080[@]}" -t 600 -map 0:v -map 1:a -map 2:a \
  -vf noise=alls=20:allf=t -c:v libx264 -preset ultrafast -b:v 7500k -minrate 7500k \
  -maxrate 7500k -bufsize 7500k -g 100 -c:a aac \
  -metadata:s:a:0 language=spa -metadata:s:a:1 language=eng "$out/videos/v01_film.mkv"
ffmpeg -loglevel error "${source_720[@]}" -t 240 -c:v mpeg4 -b:v 3M -g 100 -c:a libmp3lame \
  "$out/videos/v02_film.avi"
ffmpeg -loglevel error "${source_720[@]}" -t 240 -c:v libx264 -preset veryfast -g 100 -c:a aac \
  "$out/videos/v03_film.mp4"
ffmpeg -loglevel error -i "$out/videos/v03_film.mp4" -c copy -f hls -hls_time 4 \
  -hls_playlist_type vod "$out/videos/hls/v04_film.m3u8"
# Without an index: a Matroska written to a pipe and an AVI cut before its index.
ffmpeg -loglevel error -i "$out/videos/v03_film.mp4" -c copy -f matroska - \
  >"$out/videos/v05_noindex.mkv"
python3 -I -c 'import sys; d = open(sys.argv[1], "rb").read()
open(sys.argv[2], "wb").write(d[:d.rfind(b"idx1")])' \
  "$out/videos/v02_film.avi" "$out/videos/v06_noindex.avi"
for n in 1 2 3 4 5; do
  ffmpeg -loglevel error "${source_720[@]}" -t 45 -c:v libx264 -preset veryfast -g 50 -c:a aac \
    "$out/videos/s01e0$n.mkv"
done

{
  echo "#EXTM3U"
  for f in b01_h264_1080p50.ts b02_hevc_1080p50.ts b03_hevc10_1080p50.ts \
    b04_h264_720p25.m3u8 b05_h264_1080p60.ts b06_h264_1080p25_8m_2audio.ts \
    b07_h264_720p_textsubs.mkv b08_h264_720p_noaudio.ts "${dvb[@]}"; do
    echo "#EXTINF:-1 group-title=\"Bateria\",${f%.*}"
    echo "http://$host:$port/$f"
  done
  for f in v01_film.mkv v02_film.avi v03_film.mp4 hls/v04_film.m3u8 v05_noindex.mkv \
    v06_noindex.avi; do
    name=${f##*/}
    echo "#EXTINF:-1 group-title=\"Videos\",${name%.*}"
    echo "http://$host:$vod_port/range/$f"
  done
  for mode in norange cut truncated truncated-norange; do
    echo "#EXTINF:-1 group-title=\"Videos\",v01_film ($mode)"
    echo "http://$host:$vod_port/$mode/v01_film.mkv"
  done
  for n in 1 2 3 4 5; do
    echo "#EXTINF:-1 group-title=\"Serie\",s01e0$n"
    echo "http://$host:$vod_port/range/s01e0$n.mkv"
  done
} >"$out/bateria.m3u"

(cd "$root" && cargo run -q -p tolocha-core --example gen_fixture -- 50000) >"$out/huge_50k.m3u"
echo "Ready in $out. Serve it with: scripts/live-server.py $out --port $port --duration $secs"
echo "and the videos with: scripts/file-server.py $out/videos --port $vod_port"
