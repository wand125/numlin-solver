"""Count same-type groups in puzrs `nl-gen` output (or keep one board per type).

Two boards of the same size are the same type when, after one of the 8 rotations/reflections
(4 for non-square boards), the Jaccard overlap of their clue positions is at least THRESHOLD.

usage:
  python3 distinct.py OUT.txt            -> prints the number of types
  python3 distinct.py OUT.txt --odd      -> counts only boards with an odd number of pairs
  python3 distinct.py OUT.txt --keep F   -> writes the first board of each type to F
"""
import sys

THRESHOLD = 0.75


def boards(text):
    lines = text.split("\n")
    i = 0
    while i < len(lines):
        head = lines[i].split()
        if len(head) == 2 and all(x.isdigit() for x in head):
            h, w = map(int, head)
            rows = [r.split() for r in lines[i + 1:i + 1 + h]]
            if len(rows) == h and all(len(r) == w for r in rows):
                yield w, h, lines[i:i + 1 + h], rows
            i += 1 + h
        else:
            i += 1


def positions(w, h, rows):
    return frozenset((x, y) for y in range(h) for x in range(w) if rows[y][x] != ".")


def variants(w, h, pos):
    out = []
    for k in range(8):
        if w != h and k % 2 == 1:
            continue
        v = set()
        for x, y in pos:
            for _ in range(k % 4):
                x, y = (h - 1 - y, x) if w == h else (w - 1 - x, h - 1 - y)
            if k >= 4:
                x = w - 1 - x
            v.add((x, y))
        out.append(frozenset(v))
    return out


def same_type(a, b, w, h):
    return any(len(v & b) / len(v | b) >= THRESHOLD for v in variants(w, h, a))


def types(text, odd=False):
    kept = []          # (w, h, pos, block)
    for w, h, block, rows in boards(text):
        pos = positions(w, h, rows)
        if odd and (len(pos) // 2) % 2 == 0:
            continue
        if any(kw == w and kh == h and same_type(pos, kp, w, h) for kw, kh, kp, _ in kept):
            continue
        kept.append((w, h, pos, block))
    return kept


if __name__ == "__main__":
    text = open(sys.argv[1]).read()
    kept = types(text, odd="--odd" in sys.argv)
    if "--keep" in sys.argv:
        with open(sys.argv[sys.argv.index("--keep") + 1], "w") as f:
            for *_, block in kept:
                f.write("\n".join(block) + "\n")
    print(len(kept))
