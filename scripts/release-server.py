#!/usr/bin/env python3
"""Pretends to be the GitHub "latest release" service, to rehearse an update.

Usage: scripts/release-server.py --version 0.5.1 [--apk FILE] [--port 8780] [--bind ADDRESS]
                                 [--mode ok|forbidden|broken|cut] [--host NAME]

Build the app to ask here with `TOLOCHA_RELEASES_URL=http://HOST:8780/latest`. `--host` is the
address the device uses to reach this machine; it goes into the download links.

Modes: `forbidden` answers 403, `broken` sends something that is not a release and `cut` closes
the connection in the middle of the APK. Specification 005, research.md R-53.
"""

import argparse
import hashlib
import http.server
import json
import os

NOTES = """## Novedades

- **Guía** de programación ([más](https://example.com))
- `Acerca de`

---
Notas de licencias que no se muestran.
"""


def release(args, base):
    assets = []
    if args.apk:
        with open(args.apk, "rb") as file:
            digest = hashlib.sha256(file.read()).hexdigest()
        name = f"TolochaIPTV-{args.version}-android.apk"
        assets.append({
            "name": name,
            "size": os.path.getsize(args.apk),
            "digest": f"sha256:{digest}",
            "browser_download_url": f"{base}/{name}",
        })
    return {
        "tag_name": f"v{args.version}",
        "published_at": "2026-12-30T10:00:00Z",
        "html_url": f"{base}/releases/v{args.version}",
        "draft": False,
        "prerelease": False,
        "body": NOTES,
        "assets": assets,
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--version", required=True)
    parser.add_argument("--apk")
    parser.add_argument("--port", type=int, default=8780)
    parser.add_argument("--bind", default="127.0.0.1")
    parser.add_argument("--host", default="127.0.0.1")
    parser.add_argument("--mode", choices=["ok", "forbidden", "broken", "cut"], default="ok")
    args = parser.parse_args()
    base = f"http://{args.host}:{args.port}"

    class Handler(http.server.BaseHTTPRequestHandler):
        def send(self, status, kind, body, length=None):
            self.send_response(status)
            self.send_header("Content-Type", kind)
            self.send_header("Content-Length", str(len(body) if length is None else length))
            self.end_headers()
            self.wfile.write(body)

        def do_GET(self):
            if self.path == "/latest":
                if args.mode == "forbidden":
                    self.send(403, "text/plain", b"rate limited")
                elif args.mode == "broken":
                    self.send(200, "application/json", b'{"tag_name": ')
                else:
                    body = json.dumps(release(args, base)).encode()
                    self.send(200, "application/json", body)
            elif args.apk and self.path.endswith(".apk"):
                with open(args.apk, "rb") as file:
                    data = file.read()
                sent = data[: len(data) // 2] if args.mode == "cut" else data
                self.send(200, "application/vnd.android.package-archive", sent, len(data))
                self.close_connection = True
            else:
                self.send(200, "text/plain", b"release page")

    http.server.ThreadingHTTPServer((args.bind, args.port), Handler).serve_forever()


if __name__ == "__main__":
    main()
