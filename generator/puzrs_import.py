"""Convert puzrs `nl-gen` output to framed boards, solve each with rowscan_dfs and record the answer."""
import argparse
import json
import os
import subprocess
import sys
import tempfile
import time
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

from check import paths_from_links, find_detour
from puzzle import Frame, SYMBOLS
from shape import shape


def blocks(text):
    lines = [l for l in text.splitlines()]
    i = 0
    while i < len(lines):
        head = lines[i].split()
        if len(head) == 2 and all(h.isdigit() for h in head):
            h, w = map(int, head)
            rows = [lines[i + 1 + y].split() for y in range(h)]
            if all(len(r) == w for r in rows):
                yield h, w, rows
            i += 1 + h
        else:
            i += 1


def frame_of(h, w, rows):
    return Frame(["".join("." if v == "." else SYMBOLS[int(v) - 1] for v in r) for r in rows])


def url_of(h, w, rows):
    """puzz.link numlin URL (pzpr number16 encoding)."""
    out, gap = [], 0
    def flush():
        nonlocal gap
        while gap:
            k = min(gap, 20)
            out.append(chr(ord("f") + k))
            gap -= k
    for r in rows:
        for v in r:
            if v == ".":
                gap += 1
                continue
            flush()
            n = int(v)
            out.append(format(n, "x") if n < 16 else "-" + format(n, "02x") if n < 256 else "+" + format(n, "03x"))
    flush()
    return f"https://puzz.link/p?numlin/{w}/{h}/{''.join(out)}"


def paths_from_edges(h, w, hor, ver, rows):
    adj = {c: [] for c in range(h * w)}
    for y in range(h):
        for x in range(w - 1):
            if hor[y][x] == "1":
                a = y * w + x; adj[a].append(a + 1); adj[a + 1].append(a)
    for y in range(h - 1):
        for x in range(w):
            if ver[y][x] == "1":
                a = y * w + x; adj[a].append(a + w); adj[a + w].append(a)
    seen, paths = set(), []
    for y in range(h):
        for x in range(w):
            c = y * w + x
            if rows[y][x] == "." or c in seen:
                continue
            path, prev = [c], None
            while True:
                nxt = [d for d in adj[path[-1]] if d != prev]
                if not nxt:
                    break
                prev = path[-1]
                path.append(nxt[0])
            seen.update(path)
            paths.append(path)
    return paths


def sat_check(h, w, rows, sat, timeout):
    """SAT (cspuz numlin_sat): no solution leaving a cell empty, then exactly one full-cover solution.

    `sat` should be the latest build (flow constraints). If it has no --answer, NUMLIN_SAT_ANSWER names
    a build that has it for the full-cover step. NUMLIN_SAT_SHORT can name another build for the first
    (hard) test.
    """
    url = url_of(h, w, rows)
    def run(*opts, binary=sat):
        r = subprocess.run([binary, *opts, url], capture_output=True, text=True, timeout=timeout)
        return dict(l.split(": ", 1) for l in r.stdout.splitlines() if ": " in l)
    t0 = time.time()
    short = run("--short-only", binary=os.environ.get("NUMLIN_SAT_SHORT") or sat)
    if short.get("short-circuit") != "no":
        return {"solver": "sat", "solutions": 2, "unique": False, "elapsed": time.time() - t0, "answer": None}
    full = run("--full-cover", "--max", "2", "--answer", binary=os.environ.get("NUMLIN_SAT_ANSWER") or sat)
    n = int(full["solutions (up to 2)"])
    paths = paths_from_edges(h, w, full["answer-h"].split(","), full["answer-v"].split(","), rows) if n == 1 else None
    return {"solver": "sat", "solutions": n, "unique": n == 1, "elapsed": time.time() - t0, "answer": paths,
            "empty_cells": 0 if n == 1 else None}


def measure(item, solver, timeout, sat=None, sat_timeout=None):
    idx, (h, w, rows) = item
    frame = frame_of(h, w, rows)
    with tempfile.TemporaryDirectory() as tmp:
        f = Path(tmp) / "b.txt"
        f.write_text(frame.text(), encoding="ascii")
        try:
            run = subprocess.run([solver, "--threads", "1", "--answer-json", "--max-solutions", "2", str(f)]
                                 if "--max-solutions" in HELP else [solver, "--threads", "1", "--answer-json", str(f)],
                                 capture_output=True, text=True, timeout=timeout)
        except subprocess.TimeoutExpired:
            base = {"index": idx, "w": w, "h": h, "rows": frame.rows,
                    "pairs": sum(c != "." for r in frame.rows for c in r) // 2}
            if not sat:
                return dict(base, status="timeout")
            try:
                res = sat_check(h, w, rows, sat, sat_timeout)
            except subprocess.TimeoutExpired:
                return dict(base, status="timeout", solver="sat")
            return dict(base, status="complete", steps=None, dfs_timeout=timeout, **res)
    fields = dict(l.split(": ", 1) for l in run.stdout.splitlines() if ": " in l and not l.startswith("{"))
    answer = [json.loads(l) for l in run.stdout.splitlines() if l.startswith("{")]
    paths = paths_from_links(frame, answer[0]["links"]) if answer else None
    count = int(fields["solutions"])
    return {"index": idx, "w": w, "h": h, "rows": frame.rows, "status": "complete", "solver": "dfs",
            "solutions": count, "unique": count == 1 and find_detour(w, h, paths) is None,
            "steps": int(fields["steps"]), "elapsed": float(fields["elapsed"].split()[0]),
            "pairs": sum(c != "." for r in frame.rows for c in r) // 2,
            "empty_cells": w * h - sum(map(len, paths)) if paths else None, "answer": paths}


def main():
    global HELP
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("input", type=Path)
    ap.add_argument("--solver", required=True)
    ap.add_argument("--timeout", type=float, default=300)
    ap.add_argument("--jobs", type=int, default=1)
    ap.add_argument("--sat", help="numlin_sat binary; used when rowscan_dfs hits --timeout")
    ap.add_argument("--sat-timeout", type=float, default=7200)
    ap.add_argument("--out", type=Path, required=True)
    args = ap.parse_args()
    HELP = subprocess.run([args.solver, "--help"], capture_output=True, text=True).stdout
    items = list(enumerate(blocks(args.input.read_text())))
    with ThreadPoolExecutor(args.jobs) as pool, args.out.open("w") as out:
        for rec in pool.map(lambda it: measure(it, args.solver, args.timeout, args.sat, args.sat_timeout), items):
            if rec.get("answer"):
                rec["turn"], rec["long"] = shape(rec["w"], rec["answer"])
            out.write(json.dumps(rec) + "\n")
            out.flush()
            print(rec["index"], rec["status"], rec.get("solver"), rec.get("steps"), rec.get("elapsed"), file=sys.stderr, flush=True)


HELP = ""
if __name__ == "__main__":
    main()
