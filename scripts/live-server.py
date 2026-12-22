#!/usr/bin/env python3
"""Serves a test battery as live television (specs/003-player-controls/quickstart.md).

A plain file server sends a whole stream at once, so the player buffer behaves unlike with a real
channel. This one sends MPEG-TS and Matroska at real-time speed, turns a finished HLS playlist
into a live one and ignores `Range`. Other files are sent as they are.

Usage: scripts/live-server.py DIRECTORY [--port PORT] [--bind ADDRESS] [--duration SECONDS]

`--duration` is used for the streams whose length cannot be read (Matroska).
"""

import argparse
import http.server
import math
import os
import time
import urllib.parse

# How far ahead of real time a stream is sent, as a server with a small buffer does.
BURST_SECONDS = 2.0
TICK_SECONDS = 0.04
HLS_WINDOW = 5


def ts_duration(data):
    """Seconds between the first and the last clock reference (PCR) of an MPEG-TS, or None."""

    def pcr_at(start):
        packet = data[start:start + 188]
        if len(packet) < 188 or packet[0] != 0x47:
            return None
        # Adaptation field present, long enough and with the PCR flag.
        if not packet[3] & 0x20 or packet[4] < 7 or not packet[5] & 0x10:
            return None
        base = int.from_bytes(packet[6:11], "big") >> 7
        return base / 90000.0

    packets = len(data) // 188
    first = next((t for i in range(packets) if (t := pcr_at(i * 188)) is not None), None)
    last = next(
        (t for i in reversed(range(packets)) if (t := pcr_at(i * 188)) is not None), None
    )
    if first is None or last is None or last <= first:
        return None
    return last - first


def live_playlist(text, elapsed):
    """The window of a finished media playlist that a live one would show after `elapsed` s."""
    lines = [line.strip() for line in text.splitlines() if line.strip()]
    segments = []
    for index, line in enumerate(lines):
        if line.startswith("#EXTINF:"):
            segments.append((float(line[8:].split(",")[0]), line, lines[index + 1]))
    if not segments:
        return text
    published, total = 0, 0.0
    for duration, _, _ in segments:
        if published >= HLS_WINDOW // 2 + 1 and total + duration > elapsed:
            break
        total += duration
        published += 1
    first = max(0, published - HLS_WINDOW)
    target = math.ceil(max(duration for duration, _, _ in segments))
    out = [
        "#EXTM3U",
        "#EXT-X-VERSION:3",
        f"#EXT-X-TARGETDURATION:{target}",
        f"#EXT-X-MEDIA-SEQUENCE:{first}",
    ]
    for _, info, uri in segments[first:published]:
        out += [info, uri]
    if published == len(segments):
        out.append("#EXT-X-ENDLIST")
    return "\n".join(out) + "\n"


class Handler(http.server.SimpleHTTPRequestHandler):
    default_duration = 60.0
    # When each live playlist was first asked for.
    started = {}

    def do_GET(self):
        path = self.translate_path(urllib.parse.urlsplit(self.path).path)
        extension = os.path.splitext(path)[1].lower()
        if not os.path.isfile(path) or extension not in (".ts", ".mkv", ".m3u8"):
            super().do_GET()
        elif extension == ".m3u8":
            self.send_playlist(path)
        elif os.path.basename(path).startswith("b04_"):
            # A segment of the HLS channel: the playlist already paces them.
            super().do_GET()
        else:
            self.send_paced(path, extension)

    def send_playlist(self, path):
        start = self.started.setdefault(path, time.monotonic())
        with open(path, encoding="utf-8") as playlist:
            body = live_playlist(playlist.read(), time.monotonic() - start).encode()
        self.send_response(200)
        self.send_header("Content-Type", "application/vnd.apple.mpegurl")
        self.send_header("Content-Length", str(len(body)))
        self.send_header("Cache-Control", "no-store")
        self.end_headers()
        self.wfile.write(body)

    def send_paced(self, path, extension):
        with open(path, "rb") as stream:
            data = stream.read()
        duration = (ts_duration(data) if extension == ".ts" else None) or self.default_duration
        rate = len(data) / duration
        self.send_response(200)
        self.send_header(
            "Content-Type", "video/mp2t" if extension == ".ts" else "video/x-matroska"
        )
        self.end_headers()
        start = time.monotonic()
        sent = 0
        try:
            while sent < len(data):
                due = min(len(data), int(rate * (BURST_SECONDS + time.monotonic() - start)))
                if due > sent:
                    self.wfile.write(data[sent:due])
                    sent = due
                time.sleep(TICK_SECONDS)
        except (BrokenPipeError, ConnectionResetError):
            pass


def main():
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("directory")
    parser.add_argument("--port", type=int, default=8765)
    parser.add_argument("--bind", default="0.0.0.0")
    parser.add_argument("--duration", type=float, default=60.0)
    args = parser.parse_args()
    Handler.default_duration = args.duration

    def handler(*a, **kw):
        return Handler(*a, directory=args.directory, **kw)

    with http.server.ThreadingHTTPServer((args.bind, args.port), handler) as server:
        print(f"Serving {args.directory} live on port {args.port}", flush=True)
        try:
            server.serve_forever()
        except KeyboardInterrupt:
            pass


if __name__ == "__main__":
    main()
