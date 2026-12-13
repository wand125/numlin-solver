"""Thin out generated boards step by step toward a target pair count, publishing every valid stage.

usage:
  python3 reduce_live.py GEN.txt --tag few --solver RS --sat SAT --min-pairs LO [--emit-max HI] [--jobs 4]

GEN.txt is puzrs `nl-gen -p` output (point-symmetric boards; adjacent clues allowed, e.g. made with `-e 2`).
For each board: SAT gives the unique full-cover answer, then paths whose ends touch are joined
(with the 180-degree image of the join, so clue positions stay point-symmetric). Joins that remove
adjacent clues are tried first. A join is kept only when the shape stays varied (turn >= 0.20,
long <= --max-long) and the board is still unique (rowscan_dfs, SAT when DFS times out).
Every kept stage with no adjacent clues and pairs <= --emit-max is appended to live/TAG_<n>.jsonl
with a "t" field, so the catalog shows each step down to the target.
"""
import argparse, json, os, random, sys, time, threading
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
sys.path.insert(0, str(Path(__file__).resolve().parent))
from distinct import boards
from reduce_clues import joins, apply, frame_of, unique as dfs_unique
from puzrs_import import sat_check
from puzzle import SYMBOLS
from shape import shape

ap = argparse.ArgumentParser()
ap.add_argument("src")
ap.add_argument("--tag", required=True)
ap.add_argument("--solver", required=True)
ap.add_argument("--sat", required=True)
ap.add_argument("--min-pairs", type=int, required=True)
ap.add_argument("--emit-max", type=int, default=999)
ap.add_argument("--max-long", type=float, default=0.35)
ap.add_argument("--timeout", type=float, default=60)
ap.add_argument("--sat-timeout", type=float, default=1800)
ap.add_argument("--jobs", type=int, default=4)
ap.add_argument("--live", default="live")
ap.add_argument("--done", help="file of already reduced boards (one key per line), skipped and appended to")
a = ap.parse_args()
live = Path(a.live); live.mkdir(exist_ok=True)
lock = threading.Lock()


def log(*x):
    with lock:
        print(time.strftime("%H:%M:%S"), *x, flush=True)


def adjacent(w, h, paths):
    ends = {c for p in paths for c in (p[0], p[-1])}
    return sum(1 for c in ends if (c % w + 1 < w and c + 1 in ends) or (c + w < w * h and c + w in ends))


def check(w, h, paths):
    """(unique?, solver, seconds). DFS first, SAT when DFS gives no answer in time."""
    t0 = time.time()
    ok, st = dfs_unique(w, h, paths, a.solver, a.timeout)
    if ok is not None:
        return ok, "dfs", time.time() - t0
    rows = [["." if c == "." else str(SYMBOLS.index(c) + 1) for c in r] for r in frame_of(w, h, paths).rows]
    try:
        r = sat_check(h, w, rows, a.sat, a.sat_timeout)
    except Exception:
        return False, "sat", time.time() - t0
    return bool(r["unique"]), "sat", time.time() - t0


def emit(w, h, paths, solver, sec, start, idx):
    t, l = shape(w, paths)
    rec = {"index": idx, "w": w, "h": h, "rows": frame_of(w, h, paths).rows, "status": "complete", "solver": solver,
           "solutions": 1, "unique": True, "steps": None, "elapsed": sec, "pairs": len(paths), "empty_cells": 0,
           "answer": paths, "turn": t, "long": l, "reduced_from": start, "t": time.strftime("%Y-%m-%dT%H:%M:%S"), "tag": a.tag}
    with lock:
        with open(live / f"{a.tag}_{w}.jsonl", "a") as f:
            f.write(json.dumps(rec) + "\n")
    log("emit", a.tag, w, "pairs", len(paths), "from", start, solver, round(sec, 1), round(t, 2), round(l, 2))


def reduce_one(item):
    try:
        reduce_body(item)
    except Exception as e:
        log("error", item[0], type(e).__name__, e)


def reduce_body(item):
    idx, (w, h, block, toks) = item
    r = sat_check(h, w, toks, a.sat, a.sat_timeout)
    if not r["unique"]:
        log("skip", idx, "not unique"); return
    paths = r["answer"]
    start = len(paths)
    rng = random.Random(idx)
    log("start", idx, w, "pairs", start, "adjacent", adjacent(w, h, paths))
    while len(paths) > a.min_pairs:
        moves = [m for m in joins(w, h, paths, True) if len(paths) - len(m) >= a.min_pairs]
        rng.shuffle(moves)
        adj0 = adjacent(w, h, paths)
        scored = []
        for m in moves:
            c = apply(paths, m)
            t, l = shape(w, c)
            if t < 0.20 or l > a.max_long:
                continue
            scored.append((adjacent(w, h, c) - adj0, c))
        scored.sort(key=lambda x: x[0])          # 隣接を減らす手を先に
        for _, c in scored:
            ok, solver, sec = check(w, h, c)
            if ok:
                paths = c
                if adjacent(w, h, paths) == 0 and len(paths) <= a.emit_max:
                    emit(w, h, paths, solver, sec, start, idx)
                break
        else:
            break
    log("end", idx, w, "pairs", start, "->", len(paths), "adjacent", adjacent(w, h, paths))


items = list(enumerate(boards(open(a.src).read())))
if a.done:
    done = set(Path(a.done).read_text().split("\n")) if os.path.exists(a.done) else set()
    keys = {i: "|".join(b[2][1:]) for i, b in items}
    items = [(i, b) for i, b in items if keys[i] not in done]
    with open(a.done, "a") as f:
        for i, _ in items:
            f.write(keys[i] + "\n")
with ThreadPoolExecutor(a.jobs) as ex:
    list(ex.map(reduce_one, items))
log("done")
