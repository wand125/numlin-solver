"""Select distinct, freshly measured candidates for the reference slots."""

import argparse
import hashlib
import json
import platform
import sqlite3
import sys
from collections import OrderedDict
from dataclasses import dataclass
from pathlib import Path

from check import input_files, solve, solver_options
from gen import replay
from puzzle import Candidate, FORMAT, write_json, write_text


@dataclass(frozen=True)
class Role:
    size: tuple
    unique: bool
    minimum: float = 0.0
    maximum: float = float("inf")
    spare: bool = False

    def fits_size(self, board):
        if self.size:
            return self.size == (board.width, board.height)
        return 6 <= board.width <= 8 and 6 <= board.height <= 8

    def accepts(self, stats):
        return (stats["status"] == "complete" and stats["solutions_at_least"] > 0
                and stats["unique"] == self.unique
                and self.minimum <= stats["elapsed"] <= self.maximum
                and (not self.spare or stats["empty_cells"] > 0))


ROLES = {
    "o15a": Role((15, 15), True, 0.05, 2.0),
    "o15b": Role((15, 15), True, 0.05, 2.0),
    "o15c": Role((15, 15), True, spare=True),
    "o20a": Role((20, 20), True, 10, 60),
    "o20b": Role((20, 20), True, 10, 60),
    "o20c": Role((20, 20), True, 10, 60),
    "o19x16": Role((19, 16), False, maximum=30),
    "o23x12": Role((23, 12), False, maximum=30),
}
SMOKE = Role((), True)


def puzzle_id(board):
    """Ignore clue symbols, reflections and (on square boards) 90-degree rotations."""
    pairs = [(p[0], p[-1]) for p in board.paths]
    w, h = board.width, board.height
    forms = []
    for transpose in ((False, True) if w == h else (False,)):
        for flip_x in (False, True):
            for flip_y in (False, True):
                def transform(cell):
                    x, y = cell % w, cell // w
                    if transpose:
                        x, y = y, x
                    return (h - 1 - y if flip_y else y) * w + (w - 1 - x if flip_x else x)
                forms.append(sorted(tuple(sorted((transform(a), transform(b)))) for a, b in pairs))
    key = json.dumps([w, h, min(forms)], separators=(",", ":")).encode("ascii")
    return hashlib.sha256(key).hexdigest()


def candidates(inputs):
    for path in inputs:
        if path.is_dir() and (path / "search.sqlite3").is_file():
            path = path / "search.sqlite3"
        if path.suffix == ".sqlite3":
            db = sqlite3.connect(path.resolve().as_uri() + "?mode=ro", uri=True)
            try:
                # Release the read lock before benchmarking while a climb is still writing.
                records = db.execute(
                    "SELECT id, board FROM trials WHERE board IS NOT NULL ORDER BY id DESC"
                ).fetchall()
            finally:
                db.close()
            for trial, board in records:
                yield Candidate.from_record(json.loads(board)), f"{path}#{trial}"
        else:
            for file in input_files([path]):
                yield Candidate.read(file), str(file)


def assignment(matches):
    # An easy 15x15 with spare cells may fit three slots. Allow an earlier choice to move.
    owners = {}

    def place(role, seen):
        for key in matches[role]:
            if key in seen:
                continue
            seen.add(key)
            if key not in owners or place(owners[key], seen):
                owners[key] = role
                return True
        return False

    for role in sorted(matches, key=lambda r: len(matches[r])):
        place(role, set())
    return {role: matches[role][key] for key, role in owners.items()}


def select(inputs, roles, solver, timeout, reserved):
    matches = {role: OrderedDict() for role in roles}
    chosen = {}
    seen = set()
    checked = 0

    def settled(name):
        return name in chosen and (roles[name].unique or chosen[name][1]["canonical_solutions"] >= 2)

    for board, source in candidates(inputs):
        eligible = [name for name, role in roles.items() if role.fits_size(board)]
        if all(settled(name) for name in eligible):
            continue
        frame = board.frame()
        digest = frame.digest()
        if digest in seen:
            continue
        seen.add(digest)
        key = puzzle_id(board)
        if key in reserved:
            continue
        stats = solve(frame, solver, timeout)
        checked += 1
        for name in eligible:
            if roles[name].accepts(stats):
                entry = (board, stats, key, source)
                if not roles[name].unique and stats["canonical_solutions"] >= 2:
                    matches[name][key] = entry
                    matches[name].move_to_end(key, last=False)
                else:
                    matches[name].setdefault(key, entry)
        chosen = assignment(matches)
        if all(settled(name) for name in roles):
            break
    return chosen, checked


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("inputs", type=Path, nargs="+", help="candidate files/directories or harden runs")
    parser.add_argument("--roles", nargs="+", choices=[*ROLES, "smoke"], default=list(ROLES))
    parser.add_argument("--out", type=Path, required=True)
    solver_options(parser)
    args = parser.parse_args()
    try:
        roles = {name: SMOKE if name == "smoke" else ROLES[name] for name in args.roles}
        manifest = args.out / "manifest.json"
        retained = {}
        if manifest.exists():
            old = json.loads(manifest.read_text(encoding="utf-8"))
            if old["format"] != FORMAT:
                raise ValueError("unknown manifest format")
            retained = {name: entry for name, entry in old["selected"].items() if name not in roles}
        chosen, checked = select(args.inputs, roles, args.solver, args.timeout,
                                 {r["puzzle_id"] for r in retained.values()})
        missing = [name for name in roles if name not in chosen]
        if missing:
            raise ValueError(f"missing qualifying candidates for {', '.join(missing)} "
                             f"({checked} enumerations)")
        entries = {}
        benchmark = {"system": platform.system(), "machine": platform.machine(), "threads": 1,
                     "solver_sha256": hashlib.sha256(args.solver.read_bytes()).hexdigest()}
        for name, (board, stats, key, source) in chosen.items():
            if replay(board.width, board.height, board.origin).paths != board.paths:
                raise ValueError(f"seed replay failed for {source}")
            entries[name] = {"width": board.width, "height": board.height, "origin": board.origin,
                             "sha256": board.frame().digest(), "puzzle_id": key,
                             "source": source, "benchmark": benchmark, "check": stats}
        for name, (board, _, _, _) in chosen.items():
            write_text(args.out / (name + ".txt"), board.frame().text())
        write_json(manifest, {"format": FORMAT, "selected": dict(retained, **entries)}, indent=2)
        print(json.dumps({"selected": list(roles), "enumerations": checked, "manifest": str(manifest)}))
    except (OSError, KeyError, ValueError, RuntimeError, sqlite3.Error) as exc:
        sys.exit(f"select: {exc}")


if __name__ == "__main__":
    main()
