"""Enumerate normal forms with the public rowscan_dfs CLI and check detours."""

import argparse
import json
import os
import subprocess
import sys
import tempfile
from collections import deque
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

from puzzle import Candidate, Frame, neighbors, positive_int, positive_seconds, write_json


# A rowscan_dfs checkout next to this repository (see README.md).
DEFAULT_SOLVER = Path(__file__).resolve().parents[2] / "rowscan_dfs/target/release/rowscan_dfs"


def solver_options(parser):
    parser.add_argument("--solver", type=Path, default=os.environ.get("ROWSCAN_DFS", DEFAULT_SOLVER),
                        help="public rowscan_dfs executable (or set ROWSCAN_DFS)")
    parser.add_argument("--timeout", type=positive_seconds, default=90.0,
                        help="wall seconds per enumeration (default: 90)")


def paths_from_links(frame, links):
    """Decode reciprocal N/E/S/W bits in the original, untransformed coordinates."""
    w, h = frame.width, frame.height
    clues = "".join(frame.rows)
    if len(links) != len(clues):
        raise ValueError("wrong link count in solver answer")
    edges = []
    for cell, mask in enumerate(links):
        if type(mask) is not int or not 0 <= mask <= 15:
            raise ValueError("invalid solver edge mask")
        adjacent = []
        for bit, reverse, dx, dy in ((1, 4, 0, -1), (2, 8, 1, 0),
                                     (4, 1, 0, 1), (8, 2, -1, 0)):
            if mask & bit:
                x, y = cell % w + dx, cell // w + dy
                if not (0 <= x < w and 0 <= y < h and links[y * w + x] & reverse):
                    raise ValueError("invalid solver edge")
                adjacent.append(y * w + x)
        degrees = (1,) if clues[cell] != "." else (0, 2)
        if len(adjacent) not in degrees:
            raise ValueError("solver edge degree disagrees with clues")
        edges.append(adjacent)

    used = set()
    paths = []
    for start, clue in enumerate(clues):
        if clue == "." or start in used:
            continue
        path = [start]
        used.add(start)
        while True:
            tail = path[-1]
            following = [n for n in edges[tail] if n not in used]
            if not following:
                break
            nxt = following[0]
            path.append(nxt)
            used.add(nxt)
        if len(path) < 2 or clues[path[-1]] != clue:
            raise ValueError("solver path does not join matching clues")
        paths.append(path)
    if len(used) != sum(mask != 0 for mask in links):
        raise ValueError("solver answer contains a disconnected loop")
    return paths


def find_detour(width, height, paths):
    """Find an unused connection between distinct cells of one path (including a chord)."""
    grid = neighbors(width, height)
    owner = {v: (i, pos) for i, path in enumerate(paths) for pos, v in enumerate(path)}
    for start, (i, pos) in owner.items():
        previous = {start: None}
        queue = deque([start])
        while queue:
            cell = queue.popleft()
            for nxt in grid[cell]:
                if nxt in previous:
                    continue
                location = owner.get(nxt)
                if location is None:
                    previous[nxt] = cell
                    queue.append(nxt)
                elif location[0] == i:
                    if cell == start and abs(location[1] - pos) == 1:
                        continue
                    route = [nxt, cell]
                    while route[-1] != start:
                        route.append(previous[route[-1]])
                    return route[::-1]
    return None


def solve(frame, solver, timeout):
    with tempfile.TemporaryDirectory(prefix="numlin-refgen-") as tmp:
        board_file = Path(tmp) / "board.txt"
        board_file.write_text(frame.text(), encoding="ascii")
        try:
            run = subprocess.run([str(Path(solver).resolve()), "--threads", "1", "--answer-json",
                                  str(board_file)], capture_output=True, text=True, timeout=timeout)
        except subprocess.TimeoutExpired:
            return {"status": "timeout", "timeout": timeout}
    if run.returncode:
        raise RuntimeError(f"rowscan_dfs exited {run.returncode}: {run.stderr.strip()}")
    fields = dict(line.split(": ", 1) for line in run.stdout.splitlines() if ": " in line
                  and not line.startswith("{"))
    count, steps = int(fields["solutions"]), int(fields["steps"])
    elapsed, direction = float(fields["elapsed"].split()[0]), int(fields["direction"])
    empty = detour = None
    if count:
        answer, = [json.loads(line) for line in run.stdout.splitlines() if line.startswith("{")]
        if (answer["width"], answer["height"]) != (frame.width, frame.height):
            raise ValueError("solver answer dimensions differ")
        paths = paths_from_links(frame, answer["links"])
        empty = frame.width * frame.height - sum(map(len, paths))
        if count == 1:
            detour = find_detour(frame.width, frame.height, paths)
    unique = count == 1 and detour is None
    return {"status": "complete", "canonical_solutions": count, "unique": unique,
            "solutions": count if count == 0 or unique else None,
            "solutions_at_least": max(count, 2 if detour else 0),
            "steps": steps, "elapsed": elapsed, "direction": direction,
            "empty_cells": empty, "detour": detour}


def input_files(inputs):
    for path in inputs:
        if path.is_dir():
            yield from (p for p in sorted(path.glob("*.json")) if p.name != "manifest.json")
        else:
            yield path


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("inputs", nargs="+", type=Path, help="candidate JSON, framed text or directory")
    solver_options(parser)
    parser.add_argument("--jobs", type=positive_int, default=1)
    parser.add_argument("--unique-out", type=Path, help="save verified unique JSON candidates here")
    args = parser.parse_args()

    def check_file(path):
        board = None
        if path.suffix == ".json":
            board = Candidate.read(path)
            frame = board.frame()
        else:
            frame = Frame.parse(path.read_text(encoding="ascii"))
        result = solve(frame, args.solver, args.timeout)
        if board and args.unique_out and result.get("unique"):
            write_json(args.unique_out / (frame.digest() + ".json"), board.record())
        return dict(result, input=str(path), sha256=frame.digest())

    try:
        files = list(input_files(args.inputs))
        if not files:
            raise ValueError("no input candidates")
        with ThreadPoolExecutor(max_workers=args.jobs) as pool:
            for result in pool.map(check_file, files):
                print(json.dumps(result), flush=True)
    except (KeyError, OSError, ValueError, RuntimeError) as exc:
        sys.exit(f"check: {exc}")


if __name__ == "__main__":
    main()
