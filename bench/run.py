#!/usr/bin/env python3
"""Run the Numberlink engine matrix and check agreement on each board."""

import argparse
import csv
import json
import os
from pathlib import Path
import subprocess
import sys
import time


HERE = Path(__file__).resolve().parent
ENGINES = ("auto", "dfs", "sat")
COLUMNS = ("board", "engine", "threads", "solutions", "unique", "winner", "elapsed_seconds", "wall_seconds", "status")


def measure(solver, board, engine, threads, timeout):
    command = [str(solver), "solve", str(board), "--engine", engine, "--threads", str(threads), "--json"]
    if timeout is not None:
        command += ["--timeout", timeout]
    row = dict.fromkeys(COLUMNS, "")
    row.update(board=os.path.relpath(board), engine=engine, threads=threads)
    started = time.perf_counter()
    try:
        run = subprocess.run(command, capture_output=True, text=True, check=False)
        row["wall_seconds"] = f"{time.perf_counter() - started:.6f}"
        if run.returncode == 124:
            row["status"] = "timeout"
            return row
        if run.returncode:
            raise ValueError(run.stderr.strip() or f"exit {run.returncode}")
        result = json.loads(run.stdout)
        count, winner = result["solutions"], result["engine"]
        if count not in (0, 1, 2) or result["unique"] is not (count == 1):
            raise ValueError("inconsistent solution count and uniqueness")
        expected = "sat" if engine == "flow" else engine
        if winner not in ("dfs", "sat") or expected not in ("auto", winner):
            raise ValueError(f"unexpected winning engine {winner}")
        row.update(solutions=count, unique=str(result["unique"]).lower(), winner=winner,
                   elapsed_seconds=f'{result["elapsed_seconds"]:.6f}', status="ok")
    except (OSError, KeyError, TypeError, ValueError) as exc:
        row["status"] = "error"
        print(f"{board} ({engine}, {threads}): {exc}", file=sys.stderr)
    return row


def write_reports(directory, rows):
    directory.mkdir(parents=True, exist_ok=True)
    with (directory / "results.tsv").open("w", encoding="utf-8", newline="") as file:
        writer = csv.DictWriter(file, COLUMNS, dialect="excel-tab", lineterminator="\n")
        writer.writeheader()
        writer.writerows(rows)
    with (directory / "results.md").open("w", encoding="utf-8") as file:
        def line(values):
            file.write("| " + " | ".join(str(v).replace("|", r"\|") for v in values) + " |\n")

        line(COLUMNS)
        line(["---"] * len(COLUMNS))
        for row in rows:
            line(row[key] for key in COLUMNS)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("boards", nargs="*", type=Path, help="board files or directories of .txt boards")
    parser.add_argument("--solver", type=Path, default=HERE.parent / "target/release/numlin-solver")
    parser.add_argument("--threads", nargs="+", type=int, default=[2])
    parser.add_argument("--engines", nargs="+", choices=(*ENGINES, "flow"), default=ENGINES)
    parser.add_argument("--timeout", metavar="SECS", help="wall-clock limit per solve")
    parser.add_argument("--out-dir", type=Path, default=HERE / "results")
    args = parser.parse_args()
    if any(not 1 <= n <= 256 for n in args.threads):
        parser.error("thread counts must be in 1..256")
    boards = []
    for path in args.boards or [HERE / "boards"]:
        if path.is_dir():
            boards.extend(sorted(path.glob("*.txt")))
        elif path.is_file():
            boards.append(path)
        else:
            parser.error(f"board path does not exist: {path}")
    if not boards:
        parser.error("no board files found")
    rows = []
    for board in boards:
        group = [
            measure(args.solver.resolve(), board, engine, n, args.timeout)
            for n in args.threads for engine in args.engines
        ]
        completed = [row for row in group if row["status"] == "ok"]
        if len({row["solutions"] for row in completed}) > 1:
            print(f"{board}: solution counts disagree", file=sys.stderr)
            for row in completed:
                row["status"] = "mismatch"
        rows.extend(group)
    write_reports(args.out_dir, rows)
    return int(any(row["status"] != "ok" for row in rows))


if __name__ == "__main__":
    sys.exit(main())
