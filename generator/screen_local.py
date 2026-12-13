"""Run the line-neighbourhood screen on boards given by URL.

usage: python3 screen_local.py --cli NLGEN --sat NUMLIN_SAT [--jobs 4] [--limit 60] < LINES > OUT.tsv

Each input line ends with a puzz.link URL; anything before it is kept as a label. For every board
`--sat --full-cover --max 2 --answer` (a build that has --answer) gives a full-cover answer, and
`NLGEN nl-sol` then solves, for every line, the sub-board made of that line and the lines touching it.
Output: label, verdict, seconds, url, and what the screen reported (stage, budget_out, steps).
The screen reads NLGEN_LOCAL_SCREEN, NLGEN_LOCAL_STEPS, NLGEN_LOCAL_TOTAL_STEPS and NLGEN_LOCAL_PAIR_ONLY. Verdicts: `fail` (another answer exists: not unique),
`multi` (two full-cover answers), `none` (no full-cover answer), `pass` (the screen found nothing;
the board still needs the exact test), `slow` (the screen hit --limit).
"""
import argparse, subprocess, sys, time
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
sys.path.insert(0, str(Path(__file__).resolve().parent))
from puzrs_import import paths_from_edges

ap = argparse.ArgumentParser()
ap.add_argument("--cli", required=True)
ap.add_argument("--sat", required=True)
ap.add_argument("--jobs", type=int, default=4)
ap.add_argument("--limit", type=float, default=60)
a = ap.parse_args()


def one(line):
    label, _, url = line.rpartition(" ")
    w, h = map(int, url.split("numlin/")[1].split("/")[:2])
    t0 = time.time()
    r = subprocess.run(["nice", "-n", "10", a.sat, "--full-cover", "--max", "2", "--answer", url], capture_output=True, text=True)
    f = dict(l.split(": ", 1) for l in r.stdout.splitlines() if ": " in l)
    n = f.get("solutions (up to 2)")
    if n != "1":
        return label, {"0": "none", "2": "multi"}.get(n, "error"), time.time() - t0, url, ""
    rows = [["1"] * w for _ in range(h)]            # paths_from_edges only needs to know which cells hold a clue
    ids = [[0] * w for _ in range(h)]
    hor, ver = f["answer-h"].split(","), f["answer-v"].split(",")
    deg = [[0] * w for _ in range(h)]
    for y in range(h):
        for x in range(w - 1):
            if hor[y][x] == "1":
                deg[y][x] += 1; deg[y][x + 1] += 1
    for y in range(h - 1):
        for x in range(w):
            if ver[y][x] == "1":
                deg[y][x] += 1; deg[y + 1][x] += 1
    rows = [["1" if deg[y][x] == 1 else "." for x in range(w)] for y in range(h)]
    for i, path in enumerate(paths_from_edges(h, w, hor, ver, rows)):
        for c in path:
            ids[c // w][c % w] = i + 1
    text = f"{h} {w}\n" + "\n".join(" ".join(map(str, r_)) for r_ in ids) + "\n"
    t0 = time.time()
    try:
        o = subprocess.run(["nice", "-n", "10", a.cli, "nl-sol"], input=text, capture_output=True, text=True, timeout=a.limit).stdout.split()
        verdict = o[0] if o else "error"
        extra = " ".join(o[2:])                      # stage=pair|hood|none budget_out=N steps=N
    except subprocess.TimeoutExpired:
        verdict, extra = "slow", ""
    return label, verdict, time.time() - t0, url, extra


lines = [l.strip() for l in sys.stdin if l.strip()]
with ThreadPoolExecutor(a.jobs) as ex:
    for label, verdict, secs, url, extra in ex.map(one, lines):
        print(f"{label}\t{verdict}\t{secs:.3f}\t{url}\t{extra}", flush=True)
