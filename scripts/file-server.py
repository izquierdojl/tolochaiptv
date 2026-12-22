#!/usr/bin/env python3
"""Serves video files the ways a real server may (specs/004-video-files/quickstart.md).

The first segment of the address chooses the behaviour:
  /range/FILE              honours `Range`: the player can jump anywhere
  /norange/FILE            ignores `Range`: no jumps beyond what was received
  /cut/FILE                like /range/, but the network is lost for 10 s, 12 s after the first request
  /truncated/FILE          only the first half of the file exists on the server
  /truncated-norange/FILE  the same without `Range`

Usage: scripts/file-server.py DIRECTORY [--port PORT] [--bind ADDRESS] [--rate MBIT]
"""

import argparse
import http.server
import os
import posixpath
import re
import select
import time
import urllib.parse

MODES = ("range", "norange", "cut", "truncated", "truncated-norange")
CUT_AFTER = 12.0
CUT_FOR = 10.0
CHUNK = 65536


class Handler(http.server.BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"
    root = "."
    bytes_per_second = 5_000_000
    # When each file of /cut/ was first asked for.
    first_asked = {}

    def do_HEAD(self):
        self.do_GET()

    def locate(self):
        path = urllib.parse.unquote(urllib.parse.urlsplit(self.path).path)
        mode, _, name = posixpath.normpath(path).strip("/").partition("/")
        full = os.path.realpath(os.path.join(self.root, name))
        if mode in MODES and full.startswith(self.root + os.sep) and os.path.isfile(full):
            return mode, full
        return mode, None

    def cut_now(self, name):
        start = self.first_asked.setdefault(name, time.monotonic())
        return start + CUT_AFTER <= time.monotonic() < start + CUT_AFTER + CUT_FOR

    def do_GET(self):
        mode, name = self.locate()
        if name is None:
            self.send_error(404)
            return
        if mode == "cut" and self.cut_now(name):
            self.send_error(503)
            return
        size = os.path.getsize(name)
        if mode.startswith("truncated"):
            size //= 2
        ranges = mode not in ("norange", "truncated-norange")
        start = 0
        match = re.match(r"bytes=(\d+)-", self.headers.get("Range") or "")
        if match and ranges:
            start = int(match.group(1))
            if start >= size:
                self.send_response(416)
                self.send_header("Content-Range", f"bytes */{size}")
                self.send_header("Content-Length", "0")
                self.end_headers()
                return
            self.send_response(206)
            self.send_header("Content-Range", f"bytes {start}-{size - 1}/{size}")
        else:
            self.send_response(200)
        if ranges:
            self.send_header("Accept-Ranges", "bytes")
        self.send_header("Content-Length", str(size - start))
        self.send_header("Connection", "close")
        self.end_headers()
        self.close_connection = True
        if self.command == "GET":
            self.send_body(mode, name, start, size)

    def send_body(self, mode, name, start, size):
        began, sent = time.monotonic(), 0
        pending = b""
        with open(name, "rb") as stream:
            stream.seek(start)
            try:
                while start + sent < size:
                    if mode == "cut" and self.cut_now(name):
                        return
                    if not pending:
                        pending = stream.read(min(CHUNK, size - start - sent))
                        if not pending:
                            return
                    ahead = sent / self.bytes_per_second - (time.monotonic() - began)
                    if ahead > 0:
                        time.sleep(min(ahead, 0.2))
                        continue
                    # A full socket must not hide the moment of the cut.
                    if not select.select([], [self.connection], [], 0.2)[1]:
                        continue
                    written = self.connection.send(pending)
                    pending = pending[written:]
                    sent += written
            except OSError:
                pass


class Server(http.server.ThreadingHTTPServer):
    daemon_threads = True


def main():
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("directory")
    parser.add_argument("--port", type=int, default=8766)
    parser.add_argument("--bind", default="0.0.0.0")
    parser.add_argument("--rate", type=float, default=40.0, help="Mbit/s sent at most")
    args = parser.parse_args()
    Handler.root = os.path.realpath(args.directory)
    Handler.bytes_per_second = args.rate * 1_000_000 / 8
    with Server((args.bind, args.port), Handler) as server:
        print(f"Serving {args.directory} on port {args.port}", flush=True)
        try:
            server.serve_forever()
        except KeyboardInterrupt:
            pass


if __name__ == "__main__":
    main()
