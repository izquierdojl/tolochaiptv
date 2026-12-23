#!/usr/bin/env python3
"""Writes an XMLTV guide and the playlist that goes with it (specification 005, quickstart.md).

Usage: scripts/make-guide.py --out DIR [--channels 50] [--days 3] [--gzip] [--edge]
                             [--url http://HOST:PORT] [--stream URL]

DIR gets `guide.xml` (or `guide.xml.gz`) and `list.m3u`. `--url` is where DIR will be served,
written in the header of the playlist; `--stream` is what every channel plays. Programmes start
yesterday and last 30, 45 or 60 minutes. `--edge` adds gaps, overlaps, a missing end, a
channel without programmes, one matched by name only and a broken programme.
"""

import argparse
import gzip
import os
import random
import time
from xml.sax.saxutils import escape, quoteattr

LENGTHS = (30, 45, 60)


def stamp(seconds):
    return time.strftime("%Y%m%d%H%M%S +0000", time.gmtime(seconds))


def programmes(out, channel, start, end, rng, edge):
    at, number = start, 0
    while at < end:
        length = rng.choice(LENGTHS) * 60
        stop = at + length
        title = f"Programa {number} de {channel}"
        attributes = f"start={quoteattr(stamp(at))} stop={quoteattr(stamp(stop))}"
        if edge and number % 11 == 3:
            stop += 15 * 60  # a gap after this one
        if edge and number % 11 == 5:
            attributes = f"start={quoteattr(stamp(at))}"  # no end
        if edge and number % 11 == 7:
            attributes = f"start={quoteattr(stamp(at))} stop={quoteattr(stamp(stop + 600))}"
        if edge and number % 11 == 9:
            attributes = 'start="yesterday"'
        out.write(
            f"<programme {attributes} channel={quoteattr(channel)}>"
            f'<title lang="es">{escape(title)}</title>'
            f'<title lang="en">Programme {number} of {escape(channel)}</title>'
            f'<sub-title lang="es">Capítulo {number}</sub-title>'
            f'<desc lang="es">Descripción de «{escape(title)}» &amp; algo más.</desc>'
            f'<category lang="es">Series</category>'
            f'<episode-num system="xmltv_ns">0.{number}.0/1</episode-num>'
            "</programme>\n"
        )
        at, number = stop, number + 1


def main():
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--out", required=True)
    parser.add_argument("--channels", type=int, default=50)
    parser.add_argument("--days", type=int, default=3)
    parser.add_argument("--gzip", action="store_true")
    parser.add_argument("--edge", action="store_true")
    parser.add_argument("--url", default="http://127.0.0.1:8765")
    parser.add_argument("--stream", default="http://127.0.0.1:8872/a.ts")
    args = parser.parse_args()
    os.makedirs(args.out, exist_ok=True)
    rng = random.Random(1)
    name = "guide.xml.gz" if args.gzip else "guide.xml"
    opener = gzip.open if args.gzip else open
    now = int(time.time())
    start = (now // 3600 - 24) * 3600
    with opener(os.path.join(args.out, name), "wt", encoding="utf-8") as out:
        out.write('<?xml version="1.0" encoding="UTF-8"?>\n<tv>\n')
        for i in range(args.channels):
            out.write(
                f'<channel id="ch{i}.example"><display-name>Canal {i}</display-name></channel>\n'
            )
        for i in range(args.channels):
            if args.edge and i == 1:
                continue
            programmes(out, f"ch{i}.example", start, start + (args.days + 1) * 86400, rng, args.edge)
        out.write("</tv>\n")
    with open(os.path.join(args.out, "list.m3u"), "w", encoding="utf-8") as out:
        out.write(f'#EXTM3U x-tvg-url="{args.url}/{name}"\n')
        for i in range(args.channels):
            # The third channel is only matched by its name.
            tvg = "" if args.edge and i == 2 else f'tvg-id="ch{i}.example" '
            out.write(f'#EXTINF:-1 {tvg}group-title="Grupo {i % 5}",Canal {i}\n')
            out.write(f"{args.stream}?c={i}\n")


if __name__ == "__main__":
    main()
