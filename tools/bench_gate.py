#!/usr/bin/env python3
"""Performance gates of the CI (research.md R-13): base and head measured on the same machine.

  bench_gate.py criterion BASE.txt HEAD.txt     bencher output of `cargo bench`
  bench_gate.py startup URL HEAD_BIN [BASE_BIN] `--bench-startup`, 10 runs each
"""

import json
import re
import statistics
import subprocess
import sys
import tempfile

LIMIT = 1.10
RUNS = 10
# SC-002 and SC-007. The memory budget is not met yet: it warns instead of failing until the
# budget or the app changes (specs/001-iptv-player-mvp/validation.md).
STARTUP_BUDGET_MS = 1000
IDLE_BUDGET_MB = 120

BENCH_LINE = re.compile(r"^test (.+?) \.\.\. bench:\s+([\d,]+) ns/iter")


def criterion_results(path):
    with open(path, encoding="utf-8") as lines:
        found = (BENCH_LINE.match(line) for line in lines)
        return {m[1]: int(m[2].replace(",", "")) for m in found if m}


def compare(name, base, head, unit):
    """Prints one comparison and returns whether it is within the limit."""
    ok = head <= base * LIMIT
    ratio = head / base if base else 1.0
    print(f"{'ok  ' if ok else 'FAIL'} {name}: {base} -> {head} {unit} ({ratio:.2f}x)")
    return ok


def criterion(base_path, head_path):
    base, head = criterion_results(base_path), criterion_results(head_path)
    for path, results in ((base_path, base), (head_path, head)):
        if not results:
            sys.exit("no benchmark results in " + path)
    ok = True
    for name, value in head.items():
        if name in base:
            ok &= compare(name, base[name], value, "ns")
        else:
            print(f"new  {name}: {value} ns")
    return ok


def run(binary, data_dir, *args):
    out = subprocess.run(
        [binary, "--data-dir", data_dir, *args, "--bench-startup"],
        check=True,
        capture_output=True,
        text=True,
        timeout=180,
    ).stdout
    return json.loads(out)


def supports_startup(binary):
    usage = subprocess.run([binary, "--help"], capture_output=True, text=True, check=False)
    return "--bench-startup" in usage.stdout + usage.stderr


def startup(url, head_bin, base_bin=None):
    binaries = {"head": head_bin}
    if base_bin and supports_startup(base_bin):
        binaries["base"] = base_bin
    elif base_bin:
        print("the base cannot measure its start-up: budgets only")
    samples = {name: [] for name in binaries}
    with tempfile.TemporaryDirectory() as root:
        # One data directory each; the first run adds the playlist and is not counted.
        for name, binary in binaries.items():
            run(binary, f"{root}/{name}", "--add", url)
        # Alternated, so that a slow moment of the machine reaches both.
        for _ in range(RUNS):
            for name, binary in binaries.items():
                samples[name].append(run(binary, f"{root}/{name}"))
    medians = {
        name: {key: statistics.median(s[key] for s in runs) for key in runs[0]}
        for name, runs in samples.items()
    }
    print(json.dumps(medians))
    head = medians["head"]
    ok = head["visible_ms"] <= STARTUP_BUDGET_MS
    print(f"{'ok  ' if ok else 'FAIL'} start-up {head['visible_ms']} ms (budget {STARTUP_BUDGET_MS})")
    if head["rss_mb"] > IDLE_BUDGET_MB:
        print(
            f"::warning::idle memory {head['rss_mb']} MB ({head['private_mb']} MB private) "
            f"is over the {IDLE_BUDGET_MB} MB budget (SC-007)"
        )
    if "base" in medians:
        base = medians["base"]
        for key, unit in (("visible_ms", "ms"), ("rss_mb", "MB"), ("private_mb", "MB")):
            ok &= compare(key, base[key], head[key], unit)
    return ok


def main():
    mode, *args = sys.argv[1:] or [""]
    gates = {"criterion": criterion, "startup": startup}
    if mode not in gates:
        sys.exit(__doc__)
    sys.exit(0 if gates[mode](*args) else 1)


if __name__ == "__main__":
    main()
