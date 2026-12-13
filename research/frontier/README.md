# numlin_frontier

An experimental Rust 2021 binary and library that counts all raw Numberlink
solutions of a puzz.link board, including detours and unused cells. Its only
dependency is the adjacent [`../native`](../native) crate, used for URL decoding
and board transforms.

```sh
cargo build --release
cargo test --release
cargo run --release -- 'https://puzz.link/p?numlin/3/3/1m1'
```

```text
numlin_frontier [--transform K] [--no-bracket] [--no-detour] [--no-answer] [--max-states N] [--verbose] URL
```

`K` is 0 through 7. Answers use the transformed orientation. Bracket pruning
and answer reconstruction are enabled by default. `--no-answer` retains only
the current and next DP layers. Counts saturate at `u64::MAX`.

`--no-detour` forbids selecting three or more boundary edges of any unit
cell, excluding a line's U-turn around a single cell. The library exposes
the same rule through `Options::no_detour` (false by default). Unused cells
remain allowed.

The edge order visits vertices by row, taking right then down edges. Each
precomputed step inserts its endpoints into the old frontier, updates the
mate array, and forgets vertices with no remaining incident edges. A virtual
edge connects each clue to a labelled terminal. Slots pack an augmented
degree, a mate, and three edge-history bits into four bytes. With
`no_detour`, those bits retain the up edge, the cell's top edge, and the
right edge until the following down step transfers it to the next row.
History is cleared after use and stays zero in raw mode. Layer hash maps
use an in-crate deterministic multiply-rotate hasher. Scratch buffers are
reused, and hash maps allocate a state only when a new key is inserted. A
stack checks positional mates separately and checks repeated terminal labels
when no positional pair remains. `--no-bracket` disables both checks.

The originally specified combined bracket test is unsound. The 3×4 board
`[[0,0,0,0],[2,0,2,0],[1,0,0,1]]` has **6** raw solutions, but that test
counts only **5**. At layer 6 its frontier is vertex IDs `[4,5,6,3]`:
the processed path pairs slots `(1,3)` and terminal 2 occurs at `(0,2)`.
Those chords cross, but the processed path can bridge the future terminal
connection. One such valid solution selects edges
`[(1,2),(1,5),(2,3),(3,7),(4,5),(6,7),(8,9),(9,10),(10,11)]`.
To preserve exact counting, terminal brackets are therefore tested only
when no positional path can provide such a bridge. At that point all
terminal connections must lie in the remaining disk and cannot cross.
The counterexample is a regression test.

Layer 0 is the initial empty frontier. `total states` includes layer 0 and
every edge layer. The state limit defaults to 200,000,000 and stops as soon
as the next insertion exceeds it; abort statistics include that partial
layer. An aborted run prints `solutions: unknown (aborted)` because a final
count has not been computed. Elapsed seconds include preprocessing and
reconstruction. Verbose progress is written to stderr every 25 edges and
includes the maximum layer size.

Exit codes: 0 for at least one solution, 1 for none, 2 for argument/problem
errors, and 3 for the state limit. As in the reference binary, answer display
uses one base-62 character per clue and cannot display clue values above 61;
the library and `--no-answer` support larger positive `i32` labels.

Tests compare 67 deterministic random boards (3×3, 3×4, 4×3, 4×4) against every
edge subset with bracket pruning enabled and disabled, for both raw counts
and counts excluding trivial detours. Every filtered count must be at most
the raw count. An independent graph checker validates reconstructed answers,
including all eight transforms of the
specified 4×4 example. Additional checks cover URL decoding, thin and empty
boards, cycles, detours in all orientations, history cleanup, saturation,
state limits, and CLI behavior.

Validation on 2026-11-02: `cargo test --release` passed all 16 tests.
Sequential release measurements with bracket pruning enabled and answer
reconstruction disabled used a 15×15 board with a unique solution. The board
is not part of this repository; see [PUZZLES.md](../../PUZZLES.md).

| Flags | Solutions | Max layer states | Solver elapsed (s) | Wall time (s) |
| --- | ---: | ---: | ---: | ---: |
| `--no-answer` | 1 | 162,033 | 3.139088 | 3.14 |
| `--no-answer --no-detour` | 1 | 1,013,333 | 16.966571 | 16.98 |

Wall time was measured with `/usr/bin/time -p`. Extra edge history can split
states that merge in raw mode, increasing layer sizes even when the rule
removes solutions on other boards.
