"""Original small grids and public-CLI regressions. Run with python3 -m unittest -v."""

import json
import os
import sqlite3
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

from check import DEFAULT_SOLVER, find_detour, solve
from gen import generate, replay
from puzzle import Candidate, Frame, neighbors
from selection import ROLES, assignment, puzzle_id


ROOT = Path(__file__).resolve().parent
SOLVER = Path(os.environ.get("ROWSCAN_DFS", DEFAULT_SOLVER)).resolve()


class DetourTests(unittest.TestCase):
    def test_spare_row_allows_a_bypass(self):
        route = find_detour(5, 2, [[0, 1, 2, 3, 4]])
        self.assertIn(route[0], range(5))
        self.assertIn(route[-1], range(5))
        self.assertNotEqual(route[0], route[-1])
        self.assertTrue(all(cell >= 5 for cell in route[1:-1]))
        self.assertGreaterEqual(len(route), 4)

    def test_chord_on_a_completely_used_board(self):
        paths = [[0, 5, 6, 1], [2, 3, 4], [7, 8, 9], [10, 11, 12, 13, 14]]
        self.assertEqual(find_detour(5, 3, paths), [0, 1])

    def test_isolated_hole_between_four_different_paths(self):
        paths = [[0, 1, 2, 3, 4], [5, 6], [8, 9], [10, 11, 12, 13, 14]]
        self.assertIsNone(find_detour(5, 3, paths))

    def test_dead_ends_touch_the_path_only_once(self):
        self.assertIsNone(find_detour(5, 1, [[1, 2, 3]]))

    def test_full_parallel_columns(self):
        self.assertIsNone(find_detour(4, 3, [[x, x + 4, x + 8] for x in range(4)]))


class GeneratorTests(unittest.TestCase):
    def test_seeded_paths(self):
        for w, h in [(6, 6), (7, 8), (15, 15)]:
            for method in ("full", "sparse"):
                for seed in (0, 7, 13):
                    with self.subTest(size=(w, h), method=method, seed=seed):
                        board = generate(w, h, method, seed)
                        self.assertEqual(board, replay(w, h, board.origin))
                        cells = [v for path in board.paths for v in path]
                        self.assertEqual(len(set(cells)), len(cells))
                        if method == "full":
                            self.assertEqual(len(cells), w * h)
                            self.assertTrue(all(12 <= len(p) <= 40 for p in board.paths))
                            self.assertTrue(all(b in neighbors(w, h)[a] for a, b in zip(cells, cells[1:])))
                        else:
                            self.assertLess(len(cells), w * h)
                        self.assertEqual(Frame.parse(board.frame().text()), board.frame())

    def test_assignment_and_benchmark_limits(self):
        easy = ROLES["o15a"]
        stats = dict(status="complete", solutions_at_least=1, unique=True, elapsed=0.05, empty_cells=1)
        self.assertTrue(easy.accepts(stats))
        self.assertTrue(ROLES["o15c"].accepts(stats))
        self.assertFalse(ROLES["o15c"].accepts(dict(stats, empty_cells=0)))
        self.assertFalse(easy.accepts(dict(stats, elapsed=2.001)))
        self.assertFalse(ROLES["o20c"].accepts(dict(stats, elapsed=9.99)))
        self.assertTrue(ROLES["o20c"].accepts(dict(stats, elapsed=60)))
        rect = dict(stats, unique=False, solutions_at_least=2, elapsed=30)
        self.assertTrue(ROLES["o23x12"].accepts(rect))
        self.assertFalse(ROLES["o23x12"].accepts(dict(rect, elapsed=30.01)))
        self.assertFalse(ROLES["o23x12"].accepts(dict(rect, solutions_at_least=0)))
        self.assertFalse(easy.accepts({"status": "timeout"}))
        matches = {"a": {"both": 0, "easy": 1}, "b": {"both": 0}}
        self.assertEqual(assignment(matches), {"a": 1, "b": 0})
        b = generate(6, 6, "sparse", 0)
        reflected = [[35 - c for c in p] for p in reversed(b.paths)]
        self.assertEqual(puzzle_id(b), puzzle_id(Candidate(6, 6, reflected, b.origin)))


class PublicCliTests(unittest.TestCase):
    def test_original_15x15_boards(self):
        for method, seed, empty in (("full", 0, 0), ("sparse", 13, 1)):
            with self.subTest(method=method):
                b = generate(15, 15, method, seed)
                result = solve(b.frame(), SOLVER, 5)
                self.assertEqual(result["solutions"], 1)
                self.assertEqual(result["empty_cells"], empty)
                self.assertIsNone(result["detour"])

    def test_canonical_singleton_with_detour_and_impossible_grid(self):
        detour = solve(Frame(["1...1", "....."]), SOLVER, 5)
        self.assertEqual(detour["canonical_solutions"], 1)
        self.assertFalse(detour["unique"])
        self.assertEqual(detour["solutions_at_least"], 2)
        self.assertIsNotNone(detour["detour"])
        impossible = solve(Frame(["12", "21"]), SOLVER, 5)
        self.assertEqual(impossible["solutions"], 0)
        self.assertFalse(impossible["unique"])

    def test_generate_check_resume_select_replay(self):
        with tempfile.TemporaryDirectory() as work:
            def run(script, *args, ok=True):
                result = subprocess.run([sys.executable, "-B", str(ROOT / script), *args],
                                        env=dict(os.environ, ROWSCAN_DFS=str(SOLVER)),
                                        cwd=work, capture_output=True, text=True, timeout=30)
                if ok:
                    self.assertEqual(result.returncode, 0, result.stderr)
                else:
                    self.assertNotEqual(result.returncode, 0)
                return result.stdout

            run("gen.py", "--width", "7", "--height", "7", "--seed", "3", "--method", "sparse",
                "--out", "candidates")
            source = "candidates/sparse-7x7-3.json"
            initial = json.loads(run("check.py", source))
            self.assertTrue(initial["unique"])
            timed_out = json.loads(run("check.py", source, "--timeout", "0.000000001"))
            self.assertEqual(timed_out["status"], "timeout")
            self.assertNotIn("unique", timed_out)
            climb = [source, "--out", "run", "--seconds", "10", "--jobs", "2", "--seed", "73"]
            first = json.loads(run("harden.py", *climb, "--iterations", "32"))
            # Simulate a stop after a DB commit but before publishing its best.json.
            Path(work, "run/best.json").write_text("{}", encoding="ascii")
            second = json.loads(run("harden.py", *climb, "--iterations", "32"))
            self.assertEqual((first["trials_total"], second["trials_total"]), (32, 64))
            self.assertGreater(second["steps"], initial["steps"])
            best = Candidate.read(Path(work, "run/best.json"))
            self.assertEqual(best, replay(best.width, best.height, best.origin))
            db = sqlite3.connect(Path(work, "run/search.sqlite3"))
            try:
                accepted = db.execute("SELECT steps, stats FROM trials WHERE board IS NOT NULL "
                                      "ORDER BY id").fetchall()
            finally:
                db.close()
            steps = [s for s, _ in accepted]
            self.assertEqual(steps, sorted(steps))  # ties are accepted (plateau drift)
            self.assertTrue(all(json.loads(stats)["unique"] for _, stats in accepted))
            run("select.py", "run", "--roles", "smoke", "--out", "selected")
            answer = json.loads(run("check.py", "selected/smoke.txt"))
            self.assertTrue(answer["unique"])
            self.assertEqual(answer["steps"], second["steps"])
            run("gen.py", "--replay", "selected/manifest.json", "--role", "smoke", "--out", "copy")
            self.assertEqual(Candidate.read(Path(work, "copy/replay.json")), best)
            run("select.py", "run", "--roles", "smoke", "o15a", "--out", "missing", ok=False)
            self.assertFalse(Path(work, "missing").exists())


if __name__ == "__main__":
    unittest.main()
