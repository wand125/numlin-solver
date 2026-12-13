"""Generate independent Numberlink candidates from integer seeds."""

import argparse
import json
import random
from pathlib import Path

from puzzle import Candidate, FORMAT, SYMBOLS, dimensions, neighbors, positive_int, write_json


def snake(width, height, rng):
    transpose = rng.choice((False, True))
    across, down = (height, width) if transpose else (width, height)
    flip_x, flip_y = rng.choice((False, True)), rng.choice((False, True))
    path = []
    for row in range(down):
        for col in range(across):
            x, y = (across - 1 - col if row % 2 else col), row
            if transpose:
                x, y = y, x
            path.append((height - 1 - y if flip_y else y) * width
                        + (width - 1 - x if flip_x else x))
    return path


def backbite(path, grid, rng):
    if rng.randrange(2):
        path.reverse()
    choices = [n for n in grid[path[0]] if n != path[1]]
    if choices:
        pivot = path.index(rng.choice(choices))
        path[:pivot] = reversed(path[:pivot])


def partition(path, grid, rng, induced, lo=12, hi=40):
    """Choose cuts with a feasible suffix, so the last piece also has lo..hi cells."""
    size = len(path)
    limit = [size] * (size + 1)
    if induced:
        position = {cell: i for i, cell in enumerate(path)}
        for i in reversed(range(size)):
            chords = [position[n] for n in grid[path[i]] if position[n] > i + 1]
            limit[i] = min([limit[i + 1], *chords])

    fewest = [len(SYMBOLS) + 1] * size + [0]
    for i in reversed(range(size)):
        stop = min(i + hi, limit[i])
        if i + lo <= stop:
            fewest[i] = 1 + min(fewest[i + lo:stop + 1])
    if fewest[0] > len(SYMBOLS):
        return None
    pieces = []
    i = 0
    while i < size:
        ends = [j for j in range(i + lo, min(i + hi, limit[i]) + 1)
                if fewest[j] < len(SYMBOLS) - len(pieces)]
        end = rng.choice(ends)
        pieces.append(path[i:end])
        i = end
    return pieces


def full_paths(width, height, rng, pairs=None):
    grid = neighbors(width, height)
    size = len(grid)
    # pairs=(a, b): piece lengths so that the board has about a..b pairs.
    lo, hi = (12, 40) if pairs is None else (max(2, -(-size // pairs[1])), max(2, size // pairs[0]))
    if not 12 <= size <= 40 * len(SYMBOLS):
        raise ValueError("full boards need 12 to 2440 cells for 12..40-cell pieces")
    # Try both thoroughly mixed tours and tours retaining long straight stretches.
    # A chord within a piece already proves the proposed solution is non-unique.
    for scale in (size, size // 4, max(width, height), 4, 2):
        path = snake(width, height, rng)
        for _ in range(rng.randint(1, max(1, scale))):
            backbite(path, grid, rng)
        pieces = partition(path, grid, rng, induced=True, lo=lo, hi=hi)
        if pieces is not None:
            return pieces
    return partition(path, grid, rng, induced=False, lo=lo, hi=hi)


def sparse_paths(width, height, rng, pairs=None):
    grid = neighbors(width, height)
    if len(grid) < 3:
        raise ValueError("sparse boards need a pair and at least one spare cell")
    # Reserving a corner guarantees both a spare cell and a connected starting region.
    reserve = rng.choice((0, width - 1, len(grid) - width, len(grid) - 1))
    free = set(range(len(grid))) - {reserve}
    paths = []
    want = len(SYMBOLS) if pairs is None else rng.randint(pairs[0], pairs[1])
    mean = None if pairs is None else max(4, int(0.9 * len(grid) / want))
    while len(paths) < want:
        degree = {v: sum(n in free for n in grid[v]) for v in sorted(free)}
        starts = [v for v in degree if degree[v] > 0]
        if not starts:
            break
        low = min(degree[v] for v in starts)
        start = rng.choice([v for v in starts if degree[v] == low])
        path = [start]
        in_path = {start}
        free.remove(start)
        target = rng.randint(4, max(6, 2 * max(width, height))) if mean is None else rng.randint(max(3, mean // 2), mean * 3 // 2)
        while len(path) < target:
            tip = path[-1]
            choices = [n for n in grid[tip] if n in free
                       and sum(v in in_path for v in grid[n]) == 1]
            if not choices:
                break
            straight = 2 * tip - path[-2] if len(path) >= 2 else None
            if straight in choices and rng.random() < 0.65:
                nxt = straight
            else:
                nxt = rng.choice(choices)
            path.append(nxt)
            in_path.add(nxt)
            free.remove(nxt)
        paths.append(path)
    return paths


def on_border(width, height, cell):
    x, y = cell % width, cell // width
    return x in (0, width - 1) or y in (0, height - 1)


def sym_valid(width, height, paths):
    """Paths come in 180-degree pairs (2k, 2k+1); every clue lies off the outer ring."""
    size = width * height
    cells = [c for p in paths for c in p]
    if len(cells) != len(set(cells)) or len(paths) % 2:
        return False
    for k in range(0, len(paths), 2):
        if paths[k + 1] != [size - 1 - c for c in paths[k]]:
            return False
    return all(len(p) >= 3 and not on_border(width, height, p[0])
               and not on_border(width, height, p[-1]) for p in paths)


def sym_paths(width, height, rng, pairs=None):
    """Point-symmetric solution: each path has a distinct partner rotated by 180 degrees.
    Grow sparse pairs, then fill the board with symmetric moves (deterministic from rng)."""
    grid = neighbors(width, height)
    size = len(grid)
    rot = lambda c: size - 1 - c
    inner = lambda c: not on_border(width, height, c)
    lo, hi = pairs if pairs is not None else (16, 24)
    orbits = max(1, rng.randint(lo, hi) // 2)
    # Filling must not drift the clue count: stay within one pair-of-paths of the target.
    near = (max(lo, 2 * orbits - 2), min(hi, 2 * orbits + 2))
    free = set(range(size))
    paths = []
    mean = max(4, int(0.8 * size / (2 * orbits)))
    for _ in range(20 * orbits):
        if len(paths) >= 2 * orbits:
            break
        starts = sorted(v for v in free if inner(v) and rot(v) in free and rot(v) != v
                        and v not in grid[rot(v)] and sum(n in free for n in grid[v]) >= 2)
        if not starts:
            break
        start = rng.choice(starts)
        path, in_path = [start], {start}
        free -= {start, rot(start)}
        target = rng.randint(max(3, mean // 2), mean * 3 // 2)
        while len(path) < target:
            tip = path[-1]
            mirror = {rot(c) for c in in_path}
            choices = [n for n in grid[tip] if n in free and rot(n) in free and rot(n) != n
                       and rot(n) not in grid[n]
                       and sum(v in in_path for v in grid[n]) == 1]
            if not choices:
                break
            straight = 2 * tip - path[-2] if len(path) >= 2 else None
            nxt = straight if straight in choices and rng.random() < 0.65 else rng.choice(choices)
            path.append(nxt)
            in_path.add(nxt)
            free -= {nxt, rot(nxt)}
        while len(path) > 1 and not inner(path[-1]):
            cell = path.pop()
            free |= {cell, rot(cell)}
        if len(path) < 3:
            free |= {c for c in path} | {rot(c) for c in path}
            continue
        paths += [path, [rot(c) for c in path]]
    board = Candidate(width, height, paths, {"method": "sym", "seed": 0, "mutations": []})
    holes = size - sum(map(len, paths))
    for _ in range(40 * size):
        if holes == 0:
            break
        proposal = splice_sym(board, rng) if rng.randrange(2) else None
        if proposal is None:
            proposal = mutate_sym(board, {"seed": rng.getrandbits(62)}, record=False)
        if proposal is None:
            continue
        left = size - sum(map(len, proposal.paths))
        if left <= holes and near[0] <= len(proposal.paths) <= near[1]:
            board, holes = proposal, left
    return board.paths


def splice_sym(board, rng):
    """Re-route a path segment through an empty region next to it (and mirror it)."""
    w, h = board.width, board.height
    grid = neighbors(w, h)
    size = w * h
    owner = {c: (i, pos) for i, p in enumerate(board.paths) for pos, c in enumerate(p)}
    empty = [c for c in range(size) if c not in owner]
    if not empty:
        return None
    seed = rng.choice(empty)
    # Shortest path cell -> empty cells -> cell of the same path, longer than the segment it replaces.
    starts = [(owner[n], n) for n in grid[seed] if n in owner]
    rng.shuffle(starts)
    for (i, pa), a in starts:
        previous = {seed: a}
        queue = [seed]
        best = None
        for cell in queue:
            for n in grid[cell]:
                if n in previous:
                    continue
                if n not in owner:
                    previous[n] = cell
                    queue.append(n)
                elif owner[n][0] == i and n != a:
                    route = [n, cell]
                    while route[-1] != a:
                        route.append(previous[route[-1]])
                    route.reverse()  # a ... n
                    pb = owner[n][1]
                    gain = len(route) - 2 - (abs(pb - pa) - 1)
                    if gain > 0 and (best is None or gain > best[0]):
                        best = (gain, route, pb)
        if best is None:
            continue
        _, route, pb = best
        path = board.paths[i]
        if pa < pb:
            new = path[:pa] + route + path[pb + 1:]
        else:
            new = path[:pb] + route[::-1] + path[pa + 1:]
        paths = board.paths.copy()
        paths[i] = new
        paths[i ^ 1] = [size - 1 - c for c in new]
        if sym_valid(w, h, paths):
            return Candidate(w, h, paths, board.origin)
    return None


def mutate_sym(board, move, record=True):
    """Symmetric version of mutate(): change one path (and a donor), then mirror the change."""
    rng = random.Random(move["seed"])
    w, h = board.width, board.height
    grid = neighbors(w, h)
    size = w * h
    owner = {cell: (idx, pos) for idx, path in enumerate(board.paths)
             for pos, cell in enumerate(path)}
    for _ in range(48):
        paths = board.paths.copy()
        if not paths:
            return None
        i = rng.randrange(len(paths))
        path = paths[i] if rng.randrange(2) else paths[i][::-1]
        changed = [i]
        drop = None
        if len(path) > 3 and rng.randrange(5) == 0:
            paths[i] = path[:-1]
        else:
            hit = rng.choice(grid[path[-1]])
            if hit not in owner:
                ext, cur = [hit], hit
                # The tip may not stop on the outer ring: walk on until it is inside again.
                while on_border(w, h, cur) and len(ext) < 8:
                    options = [n for n in grid[cur] if n not in owner and n not in ext]
                    if not options:
                        break
                    cur = rng.choice(options)
                    ext.append(cur)
                paths[i] = path + ext
            else:
                j, at = owner[hit]
                if j in (i, i ^ 1):
                    continue
                donor = paths[j]
                options = [(donor[at::-1], donor[at + 1:]), (donor[at:], donor[:at])]
                options = [(take, keep) for take, keep in options if len(keep) != 1]
                if not options:
                    continue
                take, keep = rng.choice(options)
                paths[i], paths[j] = path + take, keep
                changed.append(j)
                if not keep:
                    drop = j & ~1
        for k in changed:
            paths[k ^ 1] = [size - 1 - c for c in paths[k]]
        if drop is not None:
            del paths[drop:drop + 2]
        if not sym_valid(w, h, paths):
            continue
        origin = dict(board.origin, mutations=[*board.origin["mutations"], move]) if record else board.origin
        return Candidate(w, h, paths, origin)
    return None


def generate(width, height, method, seed, pairs=None):
    dimensions(width, height)
    rng = random.Random(seed)
    builders = {"full": full_paths, "sparse": sparse_paths, "sym": sym_paths}
    paths = builders[method](width, height, rng, pairs)
    origin = {"method": method, "seed": seed, "mutations": []}
    if pairs is not None:
        origin["pairs"] = list(pairs)
    return Candidate(width, height, paths, origin)


def mutate(board, move):
    """Change edges at a tip. A graft cuts one donor edge and joins its tail to the tip."""
    if board.origin.get("method") == "sym":
        return mutate_sym(board, move)
    rng = random.Random(move["seed"])
    grid = neighbors(board.width, board.height)
    owner = {cell: (idx, pos) for idx, path in enumerate(board.paths)
             for pos, cell in enumerate(path)}
    for _ in range(24):
        paths = board.paths.copy()
        i = rng.randrange(len(paths))
        path = paths[i] if rng.randrange(2) else paths[i][::-1]
        if len(path) > 2 and rng.randrange(5) == 0:
            paths[i] = path[:-1]
        else:
            hit = rng.choice(grid[path[-1]])
            if hit not in owner:
                paths[i] = path + [hit]
            else:
                j, at = owner[hit]
                if i == j:
                    continue
                donor = paths[j]
                options = [(donor[at::-1], donor[at + 1:]), (donor[at:], donor[:at])]
                options = [(take, keep) for take, keep in options if len(keep) != 1]
                if not options:
                    continue
                take, keep = rng.choice(options)
                paths[i], paths[j] = path + take, keep
                if not keep:
                    paths.pop(j)
        origin = dict(board.origin, mutations=[*board.origin["mutations"], move])
        return Candidate(board.width, board.height, paths, origin)
    return None


def replay(width, height, origin):
    board = generate(width, height, origin["method"], origin["seed"], tuple(origin["pairs"]) if "pairs" in origin else None)
    for move in origin["mutations"]:
        board = mutate(board, move)
        if board is None:
            raise ValueError("recorded mutation could not be replayed")
    return board


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--width", type=positive_int)
    parser.add_argument("--height", type=positive_int)
    parser.add_argument("--method", choices=("full", "sparse", "sym"))
    parser.add_argument("--seed", type=int)
    parser.add_argument("--count", type=positive_int, default=1)
    parser.add_argument("--out", required=True, type=Path, help="candidate directory")
    parser.add_argument("--replay", type=Path, help="candidate JSON or a selection manifest")
    parser.add_argument("--role", help="entry to replay from a selection manifest")
    parser.add_argument("--pairs", help="target number of pairs, e.g. 11-15 (default: piece lengths 12..40)")
    args = parser.parse_args()
    try:
        if args.replay:
            data = json.loads(args.replay.read_text(encoding="utf-8"))
            if data.get("format") != FORMAT:
                raise ValueError("unsupported replay format")
            if args.role:
                data = data["selected"][args.role]
            board = replay(data["width"], data["height"], data["origin"])
            if ("paths" in data and board.paths != data["paths"]
                    or "sha256" in data and board.frame().digest() != data["sha256"]):
                raise ValueError("replayed board differs from the record")
            write_json(args.out / "replay.json", board.record())
        else:
            if None in (args.width, args.height, args.method, args.seed):
                parser.error("generation needs --width, --height, --method and --seed")
            for seed in range(args.seed, args.seed + args.count):
                pairs = tuple(int(x) for x in args.pairs.split("-")) if args.pairs else None
                board = generate(args.width, args.height, args.method, seed, pairs)
                name = f"{args.method}-{args.width}x{args.height}-{seed}.json"
                write_json(args.out / name, board.record())
    except (OSError, ValueError, KeyError) as exc:
        parser.exit(1, f"gen: {exc}\n")


if __name__ == "__main__":
    main()
