"""Monotony of a Numberlink solution (answer paths as lists of cell indices, row-major).

turn ratio  = turning cells / cells on paths. A turning cell is an inner path cell where the direction changes.
long-run    = cells in straight runs of length >= ceil(width / 2) / cells on paths. Runs are counted in cells;
              a turning cell belongs to the runs on both sides.

A solution is varied (not monotone) when turn >= MIN_TURN and long <= MAX_LONG.
Reference: puzrs beam-search 20x20 boards score turn 0.20-0.43, long 0.00-0.41; striped --fast-sym boards
score turn 0.12-0.27, long up to 0.66. Small boards (10x10, 6 pairs) use MAX_LONG 0.5 because runs of half
the width are short there.
"""
import json
import sys

MIN_TURN = 0.20
MAX_LONG = 0.35


def shape(w, paths):
    """Return (turn ratio, long-run ratio)."""
    cells = turns = 0
    runs = []
    for p in paths:
        run = 1
        for i in range(1, len(p)):
            if i > 1 and p[i] - p[i - 1] != p[i - 1] - p[i - 2]:
                turns += 1
                runs.append(run)
                run = 2      # the turning cell starts the next run too
            else:
                run += 1
        runs.append(run)
        cells += len(p)
    long = sum(r for r in runs if r >= (w + 1) // 2)
    return turns / cells, long / cells


def varied(w, paths, min_turn=MIN_TURN, max_long=MAX_LONG):
    t, l = shape(w, paths)
    return t >= min_turn and l <= max_long


def quality(w, h, pairs, paths, unique=True, conf=None, sym=True, adjacent=0):
    """0-100. Multiple solutions -> 0. Otherwise 1-100 from the mean of scores in 0..1:
    turn ratio (0.10 -> 0, 0.35 -> 1), long-run ratio (0.60 -> 0, 0.05 -> 1),
    hint sparsity pairs / sqrt(w*h) (1.2 -> 0, 0.6 -> 1) and, when conf (full-cover SAT conflicts)
    is given, difficulty log(1+conf)/log(601) (0 -> 0, 600 -> 1), so too-easy boards score lower.
    Boards whose clue placement is not 180-degree symmetric (sym=False) get 0.8 times the score, and each
    orthogonally adjacent pair of clues (adjacent=count) takes 5% off (at most 30%)."""
    if not unique:
        return 0
    t, l = shape(w, paths)
    ts = min(1, max(0, (t - .10) / .25))
    ls = min(1, max(0, (.60 - l) / .55))
    hs = min(1, max(0, (1.2 - pairs / (w * h) ** .5) / .6))
    if conf is None:
        q = round(1 + 99 * (ts + ls + hs) / 3)
    else:
        import math
        ds = min(1, math.log1p(conf) / math.log1p(600))
        q = round(1 + 99 * (ts + ls + hs + ds) / 4)
    if not sym:
        q = max(1, round(q * 0.8))
    if adjacent:
        q = max(1, round(q * max(0.7, 1 - 0.05 * adjacent)))
    return q


if __name__ == "__main__":
    # usage: python3 shape.py records.jsonl  -> prints index, turn, long, varied
    for line in open(sys.argv[1]):
        r = json.loads(line)
        if r.get("answer"):
            t, l = shape(r["w"], r["answer"])
            print(r.get("index"), f"{t:.3f}", f"{l:.3f}", varied(r["w"], r["answer"]))


def score(w, h, rows, paths, unique=True, conf=None, hand=None):
    """Catalog quality 0-100 (same as the catalog page): mean of 8 parts in 0..1 -
    turn, long, hint sparsity, difficulty (mean of available log conflicts and hand, neither -> 0.5),
    size (side 10 -> 0, 25 -> 1),
    no adjacent clues (orthogonal pair 1, diagonal pair 0.5, divided by clue cells; 0.5 -> 0), away from walls (ring 0 clue counts 1, ring 1 counts 0.5,
    divided by the number of clue cells), detour ratio (total path length / total Manhattan distance of the pairs; 1.3 -> 0, 2.0 -> 1). Non point-symmetric placement x0.8, 4-fold (90°) symmetric x1.1 (max 100). rows: list of strings/lists, "." empty."""
    import math
    if not unique:
        return 0, {}
    t, l = shape(w, paths)
    cl = [(x, y) for y in range(h) for x in range(w) if rows[y][x] != "."]
    s = set(cl)
    adj = sum(((x + 1, y) in s) + ((x, y + 1) in s) + .5 * (((x + 1, y + 1) in s) + ((x - 1, y + 1) in s)) for x, y in cl)  # 斜めは半分
    r0 = sum(min(x, y, w - 1 - x, h - 1 - y) == 0 for x, y in cl)
    r1 = sum(min(x, y, w - 1 - x, h - 1 - y) == 1 for x, y in cl)
    cl01 = lambda v: min(1, max(0, v))
    sat = None if conf is None else min(1, math.log1p(conf) / math.log1p(600))
    difficulty = [d for d in (sat, hand) if d is not None]
    parts = {"ts": cl01((t - .10) / .25), "ls": cl01((.60 - l) / .55),
             "hs": cl01((1.2 - len(paths) / (w * h) ** .5) / .6),
             "ds": sum(difficulty) / len(difficulty) if difficulty else .5,
             "zs": cl01(((w * h) ** .5 - 10) / 15), "as": 1 - min(1, (adj / len(cl) if cl else 0) / .5),
             "ws": 1 - (r0 + .5 * r1) / len(cl) if cl else 1}
    sl = sum(len(p) - 1 for p in paths)                                   # 線の長さの合計
    sd = sum(abs(p[0] % w - p[-1] % w) + abs(p[0] // w - p[-1] // w) for p in paths)   # 数字の組のマンハッタン距離の合計
    parts["rs"] = .5 if not sd else cl01((sl / sd - 1.3) / .7)            # 回り道率 1.3 -> 0, 2.0 -> 1
    # 測定済みの盤はカタログの Math.round と同じく 0.5 を切り上げる。
    # hand を渡さない既存の生成処理では従来の丸め方を保つ。
    def points(value):
        return round(value) if hand is None else math.floor(value + .5)

    q = points(1 + 99 * sum(parts.values()) / 8)
    if any((rows[y][x] != ".") != (rows[h - 1 - y][w - 1 - x] != ".") for x, y in cl):
        q = max(1, points(q * .8))
    elif w == h and all((rows[y][x] != ".") == (rows[x][w - 1 - y] != ".") for y in range(h) for x in range(w)):
        q = min(100, points(q * 1.1))         # 90° 回転でも重なる 4 回対称は点対称より上
    return q, parts
