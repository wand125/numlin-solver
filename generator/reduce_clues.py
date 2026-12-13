"""Remove clues from unique Numberlink boards by joining paths whose ends touch.

Input records come from puzrs_import.py (rows + answer paths). Each step joins
path A's end to an adjacent end of path B. With --symmetric the 180-degree
image of the join is applied too, so clue positions stay point-symmetric.
A step is kept only if rowscan_dfs still finds exactly one solution.
"""
import argparse
import json
import random
import subprocess
import sys
import tempfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

from check import find_detour, paths_from_links
from puzzle import Frame, SYMBOLS, neighbors


def frame_of(w, h, paths):
    grid = [["."] * w for _ in range(h)]
    for k, p in enumerate(paths):
        for c in (p[0], p[-1]):
            grid[c // w][c % w] = SYMBOLS[k]
    return Frame(["".join(r) for r in grid])


def unique(w, h, paths, solver, timeout):
    """True when the clues of `paths` have exactly one solution (no detour either)."""
    frame = frame_of(w, h, paths)
    with tempfile.TemporaryDirectory() as tmp:
        f = Path(tmp) / "b.txt"
        f.write_text(frame.text(), encoding="ascii")
        try:
            run = subprocess.run([solver, "--threads", "1", "--max-solutions", "2", "--answer-json", str(f)],
                                 capture_output=True, text=True, timeout=timeout)
        except subprocess.TimeoutExpired:
            return None, None
    fields = dict(l.split(": ", 1) for l in run.stdout.splitlines() if ": " in l and not l.startswith("{"))
    if int(fields["solutions"]) != 1 or fields.get("complete") != "true":
        return False, None
    if find_detour(w, h, paths):
        return False, None
    return True, {"steps": int(fields["steps"]), "elapsed": float(fields["elapsed"].split()[0])}


def joins(w, h, paths, symmetric):
    """Candidate moves: lists of (i, end_i, j, end_j) joins to apply together."""
    grid = neighbors(w, h)
    size = w * h
    end_of = {}
    for k, p in enumerate(paths):
        end_of[p[0]] = (k, 0)
        end_of[p[-1]] = (k, 1)
    moves = []
    for a, (i, ei) in end_of.items():
        for b in grid[a]:
            if b in end_of and a < b:
                j, ej = end_of[b]
                if i == j:
                    continue
                move = [(i, ei, j, ej)]
                if symmetric:
                    ra, rb = size - 1 - a, size - 1 - b
                    if {ra, rb} != {a, b}:
                        if ra not in end_of or rb not in end_of:
                            continue
                        (i2, e2), (j2, f2) = end_of[ra], end_of[rb]
                        if i2 == j2 or {i2, j2} & {i, j}:
                            continue
                        move.append((i2, e2, j2, f2))
                moves.append(move)
    return moves


def apply(paths, move):
    paths = [list(p) for p in paths]
    gone = set()
    for i, ei, j, ej in move:
        a = paths[i] if ei == 1 else paths[i][::-1]   # a ends at the joined cell
        b = paths[j] if ej == 0 else paths[j][::-1]   # b starts at the joined cell
        paths[i] = a + b
        paths[j] = []
        gone.add(j)
    return [p for k, p in enumerate(paths) if k not in gone]


def reduce(rec, args):
    w, h = rec["w"], rec["h"]
    paths = rec["answer"]
    rng = random.Random(args.seed * 7919 + rec["index"])
    stats = {"steps": rec["steps"], "elapsed": rec["elapsed"]}
    tried = 0
    while len(paths) > args.min_pairs:
        moves = joins(w, h, paths, args.symmetric)
        moves = [m for m in moves if len(paths) - len(m) >= args.min_pairs]
        rng.shuffle(moves)
        for move in moves:
            tried += 1
            candidate = apply(paths, move)
            ok, st = unique(w, h, candidate, args.solver, args.timeout)
            if ok:
                paths, stats = candidate, st
                break
        else:
            break
    rows = frame_of(w, h, paths).rows
    return dict(rec, rows=rows, answer=paths, pairs=len(paths), steps=stats["steps"],
                elapsed=stats["elapsed"], unique=True, reduced_from=rec["pairs"], tried=tried)


def main():
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("input", type=Path, help="JSON lines from puzrs_import.py")
    ap.add_argument("--solver", required=True)
    ap.add_argument("--min-pairs", type=int, default=16)
    ap.add_argument("--symmetric", action="store_true")
    ap.add_argument("--timeout", type=float, default=120)
    ap.add_argument("--jobs", type=int, default=1)
    ap.add_argument("--seed", type=int, default=0)
    ap.add_argument("--out", type=Path, required=True)
    args = ap.parse_args()
    recs = [json.loads(l) for l in args.input.open() if l.strip()]
    recs = [r for r in recs if r.get("unique")]
    with ThreadPoolExecutor(args.jobs) as pool, args.out.open("w") as out:
        for r in pool.map(lambda rec: reduce(rec, args), recs):
            out.write(json.dumps(r) + "\n")
            out.flush()
            print(r["index"], r["reduced_from"], "->", r["pairs"], round(r["elapsed"], 2), file=sys.stderr, flush=True)


if __name__ == "__main__":
    main()
