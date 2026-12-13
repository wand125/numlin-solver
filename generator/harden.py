"""Climb single-thread rowscan_dfs steps while preserving Numberlink uniqueness."""

import argparse
import fcntl
import hashlib
import json
import math
import random
import sqlite3
import sys
import time
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

from check import find_detour, solve, solver_options
from gen import mutate, replay
from puzzle import Candidate, positive_int, positive_seconds, write_json


def encoded(value):
    return json.dumps(value, sort_keys=True, separators=(",", ":")).encode("utf-8")


def trial_seed(search_seed, trial):
    digest = hashlib.sha256(f"{search_seed}/{trial}".encode("ascii")).digest()
    return int.from_bytes(digest[:8], "big") >> 1  # positive SQLite INTEGER


def score(stats):
    """Unique boards rank by steps; non-unique boards (repair mode) by fewer solutions."""
    if stats.get("unique"):
        return (1, stats["steps"])
    return (0, -stats.get("solutions_at_least", 1 << 62))


def evaluate(board, move, solver, timeout, deadline, repair=False, pairs=None):
    proposal = mutate(board, move)
    if proposal is None:
        return "no_move", None, {}
    pairs = pairs or board.origin.get("pairs")
    if pairs and not pairs[0] <= len(proposal.paths) <= pairs[1]:
        # Keep the clue count at the level the board was generated for.
        return "pairs", None, {}
    detour = None if repair else find_detour(proposal.width, proposal.height, proposal.paths)
    if detour:
        # The constructed witness and its detour already exhibit two solutions.
        return "detour", None, {"detour": detour}
    remaining = deadline - time.monotonic()
    if remaining <= 0:
        return "deadline", None, {}
    stats = solve(proposal.frame(), solver, min(remaining, timeout))
    if stats["status"] == "timeout":
        return ("deadline" if remaining < timeout else "timeout"), None, stats
    if not stats["unique"]:
        return "nonunique", (proposal if repair and stats["solutions_at_least"] > 0 else None), stats
    return "unique", proposal, stats


def base_state(db, args, source, deadline):
    db.execute("CREATE TABLE IF NOT EXISTS setup (config TEXT NOT NULL)")
    db.execute("""CREATE TABLE IF NOT EXISTS trials (
        id INTEGER PRIMARY KEY, parent INTEGER, mutation_seed INTEGER, outcome TEXT NOT NULL,
        steps INTEGER, stats TEXT NOT NULL, board TEXT)""")
    config = {"seed": args.seed, "source": hashlib.sha256(encoded(source.record())).hexdigest(),
              "solver": hashlib.sha256(args.solver.read_bytes()).hexdigest()}
    previous = db.execute("SELECT config FROM setup").fetchone()
    if previous:
        if json.loads(previous[0]) != config:
            raise ValueError("checkpoint seed, source board or solver build differs")
    else:
        if replay(source.width, source.height, source.origin).paths != source.paths:
            raise ValueError("initial board does not match its seed history")
        remaining = deadline - time.monotonic()
        if remaining <= 0:
            raise ValueError("time limit expired before the initial check")
        stats = solve(source.frame(), args.solver, min(args.timeout, remaining))
        if not stats.get("unique") and not (args.repair and stats.get("solutions_at_least", 0) > 0):
            raise ValueError(f"initial board requires a proven unique solution: {stats}")
        with db:
            db.execute("INSERT INTO setup VALUES (?)", (json.dumps(config),))
            db.execute("INSERT INTO trials VALUES (0, NULL, NULL, 'initial', ?, ?, ?)",
                       (stats["steps"], json.dumps(stats), json.dumps(source.record())))
    best_id, record, stats = db.execute(
        "SELECT id, board, stats FROM trials WHERE board IS NOT NULL ORDER BY id DESC LIMIT 1"
    ).fetchone()
    next_id = db.execute("SELECT MAX(id) + 1 FROM trials").fetchone()[0]
    return best_id, Candidate.from_record(json.loads(record)), json.loads(stats), next_id


def search(db, args, source, deadline):
    best_id, best, best_stats, next_id = base_state(db, args, source, deadline)
    best_file = args.out / "best.json"
    # best/best_stats is the current state of the walk; top/top_stats the hardest board seen.
    top, top_stats = best, best_stats
    if best_file.exists():
        previous = json.loads(best_file.read_text(encoding="utf-8"))
        if "check" in previous and score(previous["check"]) > score(top_stats):
            top, top_stats = Candidate.from_record(previous), previous["check"]
    write_json(best_file, dict(top.record(), check=top_stats))
    first_id = next_id
    with ThreadPoolExecutor(max_workers=args.jobs) as pool:
        while time.monotonic() < deadline:
            count = args.jobs
            if args.iterations is not None:
                count = min(count, args.iterations - (next_id - first_id))
            if count == 0:
                break
            parent = best_id
            pending = []
            for trial in range(next_id, next_id + count):
                move = {"search_seed": args.seed, "trial": trial, "seed": trial_seed(args.seed, trial)}
                task = pool.submit(evaluate, best, move, args.solver, args.timeout, deadline, args.repair, args.pairs)
                pending.append((trial, move["seed"], task))
            # Commit a batch in trial order, independent of worker completion order.
            stopped = False
            with db:
                for trial, seed, task in pending:
                    outcome, proposal, stats = task.result()
                    if outcome == "deadline":
                        stopped = True
                        break
                    record = None
                    # Ties are accepted so the search can drift across plateaus (many boards start at 0 steps).
                    worse_ok = False
                    if (proposal is not None and args.temp > 0 and stats.get("unique") and best_stats.get("unique")
                            and stats["steps"] < best_stats["steps"]):
                        # Simulated annealing on log(steps): accept a worse board now and then.
                        drop = math.log1p(best_stats["steps"]) - math.log1p(stats["steps"])
                        worse_ok = drop <= args.temp * random.Random(seed).expovariate(1.0)
                    if proposal is not None and (worse_ok or score(stats) >= score(best_stats) and (
                            score(stats) > score(best_stats) or args.drift)):
                        outcome = "accepted"
                        best_id, best, best_stats = trial, proposal, stats
                        record = json.dumps(best.record())
                    elif proposal is not None:
                        outcome = "no_gain"
                    db.execute("INSERT INTO trials VALUES (?, ?, ?, ?, ?, ?, ?)",
                               (trial, parent, seed, outcome, stats.get("steps"),
                                json.dumps(stats), record))
                    next_id = trial + 1
            if best_id != parent and score(best_stats) >= score(top_stats):
                top, top_stats = best, best_stats
                write_json(best_file, dict(top.record(), check=top_stats))
                state = "unique" if top_stats.get("unique") else f"{top_stats['solutions_at_least']} solutions"
                print(f"trial {best_id}: {top_stats['steps']} steps ({state})", file=sys.stderr, flush=True)
            if stopped:
                break
    return {"trials_this_run": next_id - first_id, "trials_total": next_id - 1,
            "current_trial": best_id, "current_steps": best_stats["steps"],
            "steps": top_stats["steps"], "best": str(best_file)}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("input", type=Path, help="seeded, unique candidate JSON")
    parser.add_argument("--seed", required=True, type=int, help="search seed")
    parser.add_argument("--seconds", required=True, type=positive_seconds,
                        help="wall-clock budget for this invocation")
    parser.add_argument("--jobs", type=positive_int, default=1)
    parser.add_argument("--no-drift", dest="drift", action="store_false",
                        help="accept only strict improvements (default: also accept ties)")
    parser.add_argument("--temp", type=float, default=0.0,
                        help="annealing temperature on log(steps); 0 = hill climb (default)")
    parser.add_argument("--pairs", type=lambda v: [int(x) for x in v.split("-")],
                        help="allowed pair count a-b for proposals (default: the board's generation range)")
    parser.add_argument("--repair", action="store_true",
                        help="start from a non-unique board and first reduce its solution count")
    parser.add_argument("--iterations", type=positive_int, help="optional proposal limit per invocation")
    parser.add_argument("--out", required=True, type=Path, help="new or existing run directory")
    solver_options(parser)
    args = parser.parse_args()
    deadline = time.monotonic() + args.seconds
    try:
        source = Candidate.read(args.input)
        args.out.mkdir(parents=True, exist_ok=True)
        with (args.out / ".lock").open("a") as lock:
            try:
                fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
            except BlockingIOError:
                raise ValueError(f"another search is writing to {args.out}") from None
            db = sqlite3.connect(args.out / "search.sqlite3")
            try:
                print(json.dumps(search(db, args, source, deadline)), flush=True)
            finally:
                db.close()
    except KeyboardInterrupt:
        sys.exit(130)
    except (OSError, ValueError, KeyError, RuntimeError, sqlite3.Error) as exc:
        sys.exit(f"harden: {exc}")


if __name__ == "__main__":
    main()
