"""Shared grid, framed-text and seeded candidate formats."""

import argparse
import hashlib
import json
import math
import os
import tempfile
from dataclasses import dataclass
from functools import lru_cache
from pathlib import Path


SYMBOLS = "123456789abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ"
FORMAT = "numlin-refgen/1"


def dimensions(width, height):
    if not (1 <= width <= 64 and 1 <= height <= 64):
        raise ValueError("rowscan_dfs requires dimensions between 1 and 64")


@lru_cache(maxsize=32)
def neighbors(width, height):
    dimensions(width, height)
    grid = []
    for cell in range(width * height):
        x, y = cell % width, cell // width
        grid.append(tuple(other for other, valid in (
            (cell - width, y > 0), (cell + 1, x + 1 < width),
            (cell + width, y + 1 < height), (cell - 1, x > 0)
        ) if valid))
    return tuple(grid)


@dataclass
class Frame:
    rows: list

    def __post_init__(self):
        if not self.rows:
            raise ValueError("empty grid")
        dimensions(self.width, self.height)
        cells = "".join(self.rows)
        if any(len(row) != self.width for row in self.rows):
            raise ValueError("inconsistent row width")
        clues = set(cells) - {"."}
        if not clues or any(s not in SYMBOLS or cells.count(s) != 2 for s in clues):
            raise ValueError("each clue must have exactly two endpoints")

    @property
    def width(self):
        return len(self.rows[0])

    @property
    def height(self):
        return len(self.rows)

    @classmethod
    def parse(cls, text):
        lines = text.strip().splitlines()
        if (len(lines) < 3 or lines[0] != lines[-1]
                or lines[0] != "-" * len(lines[1])):
            raise ValueError("invalid dashed frame")
        return cls(lines[1:-1])

    def text(self):
        border = "-" * self.width
        return "\n".join([border, *self.rows, border, ""])

    def digest(self):
        return hashlib.sha256(self.text().encode("ascii")).hexdigest()


@dataclass
class Candidate:
    width: int
    height: int
    paths: list
    origin: dict

    def __post_init__(self):
        grid = neighbors(self.width, self.height)
        if not 1 <= len(self.paths) <= len(SYMBOLS):
            raise ValueError("a framed puzzle needs 1 to 61 pairs")
        used = set()
        for path in self.paths:
            if len(path) < 2:
                raise ValueError("a path needs at least two cells")
            for i, cell in enumerate(path):
                if type(cell) is not int or not 0 <= cell < len(grid) or cell in used:
                    raise ValueError("invalid or repeated witness cell")
                if i and cell not in grid[path[i - 1]]:
                    raise ValueError("non-adjacent witness cells")
                used.add(cell)

    def frame(self):
        cells = ["."] * (self.width * self.height)
        for symbol, path in zip(SYMBOLS, self.paths):
            cells[path[0]] = cells[path[-1]] = symbol
        return Frame(["".join(cells[i:i + self.width])
                      for i in range(0, len(cells), self.width)])

    def record(self):
        return {"format": FORMAT, "width": self.width, "height": self.height,
                "origin": self.origin, "paths": self.paths}

    @classmethod
    def from_record(cls, record):
        if record.get("format") != FORMAT:
            raise ValueError("expected a numlin-refgen candidate")
        origin = record["origin"]
        if (origin.get("method") not in ("full", "sparse", "sym") or type(origin.get("seed")) is not int
                or not isinstance(origin.get("mutations"), list)):
            raise ValueError("invalid seed or generation method")
        return cls(record["width"], record["height"], record["paths"], origin)

    @classmethod
    def read(cls, path):
        return cls.from_record(json.loads(Path(path).read_text(encoding="utf-8")))


def write_text(path, text):
    """Readers see the previous complete file or the next complete file."""
    path = Path(path)
    path.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=path.parent) as staging:
        pending = Path(staging) / path.name
        pending.write_text(text, encoding="utf-8")
        os.replace(pending, path)


def write_json(path, data, indent=None):
    separators = (",", ":") if indent is None else None
    write_text(path, json.dumps(data, ensure_ascii=False, indent=indent, separators=separators) + "\n")


def positive_int(text):
    value = int(text)
    if value < 1:
        raise argparse.ArgumentTypeError("expected a positive integer")
    return value


def positive_seconds(text):
    value = float(text)
    if not math.isfinite(value) or value <= 0:
        raise argparse.ArgumentTypeError("expected a positive finite duration in seconds")
    return value
