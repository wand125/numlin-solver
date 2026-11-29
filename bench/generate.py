#!/usr/bin/env python3
"""Generate original Numberlink boards from seeded grid paths."""

import argparse
from pathlib import Path
import random


def snake(size):
    return [
        y * size + (x if y % 2 == 0 else size - 1 - x)
        for y in range(size)
        for x in range(size)
    ]


def backbite(path, size, rng):
    for _ in range(5 * len(path)):
        if rng.randrange(2):
            path.reverse()
        y, x = divmod(path[-1], size)
        neighbors = [
            yy * size + xx
            for xx, yy in ((x - 1, y), (x + 1, y), (x, y - 1), (x, y + 1))
            if 0 <= xx < size and 0 <= yy < size and yy * size + xx != path[-2]
        ]
        if neighbors:
            cut = path.index(rng.choice(neighbors)) + 1
            path[cut:] = reversed(path[cut:])


def segments(path, shortest, longest, rng):
    start = 0
    while start < len(path):
        end = min(start + rng.randint(shortest, longest), len(path))
        if len(path) - end == 1:
            end = len(path)
        yield path[start:end]
        start = end


def make_board(size, seed, family):
    rng = random.Random(f"{size}/{seed}/{family}")
    path = snake(size)
    if family == "mixed":
        backbite(path, size, rng)
        pieces = segments(path, max(4, size // 2), size * 3 // 2, rng)
    else:
        lanes = [path[i:i + size] for i in range(0, len(path), size)]
        if family == "detour":
            # Leave two adjacent cells beside the outermost edge of the next lane.
            lanes[-1] = lanes[-1][:-2]
        pieces = (piece for lane in lanes for piece in segments(lane, 4, 10, rng))
    cells = [0] * len(path)
    for number, piece in enumerate(pieces, 1):
        cells[piece[0]] = cells[piece[-1]] = number
    rows = [cells[i:i + size] for i in range(0, len(cells), size)]
    for _ in range(rng.randrange(4)):
        rows = list(zip(*reversed(rows)))
    if rng.randrange(2):
        rows.reverse()
    frame = "-" * size
    return "\n".join([frame, *(" ".join(str(v) if v else "." for v in row) for row in rows), frame]) + "\n"


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--sizes", type=int, nargs="+", default=[10, 20, 30])
    parser.add_argument("--seeds", type=int, nargs="+", default=[17])
    parser.add_argument("--out-dir", type=Path, default=Path(__file__).with_name("boards"))
    args = parser.parse_args()
    if any(not 10 <= size <= 30 for size in args.sizes):
        parser.error("sizes must be in 10..30")
    args.out_dir.mkdir(parents=True, exist_ok=True)
    for size in args.sizes:
        for seed in args.seeds:
            for family in ("unique", "detour", "mixed"):
                path = args.out_dir / f"{size}x{size}-seed{seed}-{family}.txt"
                path.write_text(make_board(size, seed, family), encoding="utf-8")


if __name__ == "__main__":
    main()
