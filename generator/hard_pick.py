"""Pick the hardest boards (by full-cover SAT conflicts) from puzrs `nl-gen -p` output, one per type.

usage: python3 hard_pick.py TYPES.txt OUT.txt --sat NUMLIN_SAT [--top 10] [--jobs 4]
SRC.txt may be raw generator output: boards are ranked by conflicts and taken greedily, skipping a board
of the same type (distinct.same_type) as one already taken. Boards with more than one full-cover
solution are dropped. Prints the conflicts of the kept boards and a histogram of all.
"""
import argparse, re, subprocess, sys
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
sys.path.insert(0, str(Path(__file__).resolve().parent))
from distinct import boards, positions, same_type

SYM = "123456789abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ"


def url_of(w, h, rows):
    out, gap = [], 0
    def flush():
        nonlocal gap
        while gap:
            k = min(gap, 20); out.append(chr(ord("f") + k)); gap -= k
    for r in rows:
        for c in r:
            if c == ".":
                gap += 1; continue
            flush(); v = int(c) if c.isdigit() else SYM.index(c) + 1   # puzrs は 10 以上も 10 進の 1 語
            out.append(format(v, "x") if v < 16 else "-" + format(v, "02x") if v < 256 else "+" + format(v, "03x"))
    flush()
    return f"https://puzz.link/p?numlin/{w}/{h}/{''.join(out)}"


ap = argparse.ArgumentParser()
ap.add_argument("src"); ap.add_argument("out")
ap.add_argument("--sat", required=True)
ap.add_argument("--top", type=int, default=10)
ap.add_argument("--jobs", type=int, default=4)
a = ap.parse_args()
bs = list(boards(open(a.src).read()))


def conf(b):
    w, h, block, rows = b
    o = subprocess.run(["nice", "-n", "10", a.sat, "--full-cover", "--stats", "--max", "2", url_of(w, h, rows)],
                       capture_output=True, text=True, timeout=600).stdout
    m = re.search(r"conflicts: (\d+)", o)
    sols = re.search(r"solutions[^:]*: (\d+)", o)
    if not m or (sols and int(sols.group(1)) != 1):
        return -1
    return int(m.group(1))


with ThreadPoolExecutor(a.jobs) as ex:
    cs = list(ex.map(conf, bs))
ranked = sorted(((c, b) for c, b in zip(cs, bs) if c >= 0), key=lambda x: -x[0])
picked = []
for c, b in ranked:
    w, h, _, rows = b
    pos = positions(w, h, rows)
    if any(pw == w and ph == h and same_type(pos, pp, w, h) for _, (pw, ph, _, _), pp in picked):
        continue
    picked.append((c, b, pos))
    if len(picked) >= a.top:
        break
with open(a.out, "w") as f:
    for c, b, _ in picked:
        f.write("\n".join(b[2]) + "\n")
vals = sorted(c for c in cs if c >= 0)
q = lambda p: vals[min(len(vals) - 1, int(p * len(vals)))] if vals else None
print(f"boards {len(bs)} unique {len(vals)} median {q(.5)} p90 {q(.9)} p99 {q(.99)} max {vals[-1] if vals else None}")
print("kept", [c for c, _, _ in picked])
