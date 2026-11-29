# numlin-solver

A Rust library and command-line solver for Numberlink. It reports whether a board has zero, one, or multiple solutions and can draw the first solution. [日本語](README.ja.md)

Connect the two clues of each label with a simple path of horizontal and vertical edges. Paths cannot share cells. Unused cells are allowed. The engines search a canonical form that removes local shortcuts. When they find exactly one canonical solution, the solver looks for an unused route between two cells of the same path. Replacing that section gives a second solution, so the board is reported as multiple.

## Build

Use a current stable Rust toolchain, Git, and a C++ compiler for the SAT backend. From the repository root, build the CLI or install it on your path.

```sh
cargo build --release --locked
cargo install --path . --locked
```

## CLI

```sh
numlin-solver solve bench/smoke.txt --engine auto --threads 2 --answer
numlin-solver solve 'https://puzz.link/p?numlin/4/2/1h12h2' --engine sat --threads 2 --timeout 5 --json
numlin-solver convert bench/smoke.txt --to url
numlin-solver convert 'p?numlin/4/2/1h12h2' --to text
```

The first example reports multiple solutions. The third path can replace its last horizontal edge with a turn through the two empty cells below it.

| Command or option | Meaning |
| --- | --- |
| `solve FILE\|URL` | Report the solution count category, uniqueness, winning engine, and its solve time in seconds. |
| `--engine auto\|dfs\|sat` | Select the engine. The default is `auto`. |
| `--threads N` | Search threads, from 1 to 256. The default is the available parallelism, capped at 256. |
| `--answer` | Draw the first solution, or include its edge masks and detour in JSON. |
| `--json` | Write one JSON object to standard output. |
| `--timeout SECS` | Wall-clock limit including worker startup. Fractional seconds are accepted. Zero expires immediately. The default has no deadline. |
| `convert FILE\|URL --to url\|text` | Write a puzz.link URL or a dashed-frame text board. Framed text preserves alphabetic clue labels. |
| `-h`, `--help`, `-V`, `--version` | Show help or the CLI version. Each subcommand also accepts `--help`. |

In JSON, `solutions` is 0, 1, or 2, with 2 meaning **at least two**. `unique` includes the detour check. `canonical_solutions` is the winning engine's count before that check. DFS can report counts above two and SAT stops at two. `engine` is `dfs` or `sat`. `elapsed_seconds` measures the winning worker's search and detour check. With `--answer`, `first_solution` is a row-major array and `detour` lists cell indices, including both ends of the replacement section. An unavailable answer or detour is `null`.

Exit status is 0 for any completed solve, including an unsolvable board, 2 for input or worker errors, 124 for timeout, and 130 for Ctrl-C. Interrupting a solve stops and reaps its workers.

### Input formats

Both commands accept a UTF-8 file or a puzz.link URL. URLs are decoded locally. Boards may be 1–64 cells wide and high, with 1–254 pairs. Each clue must occur twice.

- **Nikoli text** uses one row per line. A dot is an empty cell. Write labels 1–9 directly, 10–99 as `,10` through `,99`, and larger labels up to 4095 as `,{100}` through `,{4095}`. With no dots, the reader interprets the grid as filled paths and extracts the two endpoints of each label.
- **Framed text** uses a row of hyphens above and below the board. A cell is a dot, a number, or a single ASCII letter. Separate cells with spaces when a label has several digits.
- **puzz.link** accepts both a full `https://puzz.link/p?numlin/…` URL and `p?numlin/…`. Numeric labels survive conversion. If a board contains letters, URL export renumbers all pairs in order of first appearance.

### Engines

`auto` runs DFS and SAT in separate processes, accepts the first successful result, and stops the other worker. It splits the thread budget evenly and gives an odd extra thread to DFS. With `--threads 1` it still runs one thread per engine. For a strict one-thread run, select `dfs` or `sat`. A two-thread auto run uses one search thread per engine.

`dfs` races row-scan directions with a default budget of 10,000,000 steps. Use it for the DFS canonical count or to reproduce a DFS result. `sat` splits the search into cubes, solves them with the CSP/SAT backend, and stops after two canonical answers. On boards with multiple solutions, the first solution can depend on the engine and scheduling. [rowscan_dfs README](https://github.com/wand125/rowscan_dfs/blob/a75970948164bc0982c03b0c85587b8bbfc8189d/README.md) · [cspuz_core fork notes](https://github.com/wand125/cspuz_core/blob/1ce42c5d53bc5d604e09abb7b34aa3596b4bd13d/NUMLIN-FORK.md)

## Rust library

Add the library to the calling crate's `Cargo.toml`.

```toml
[dependencies]
numlin_solver = { git = "https://github.com/wand125/numlin-solver" }
```

```rust
use numlin_solver::{solve, Board, Options, Selection};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let board = Board::parse("1..1\n2..2")?;
    let options = Options { engine: Selection::Dfs, threads: 1, ..Options::default() };
    let solution = solve(&board, &options)?;
    assert!(solution.is_unique());
    if let Some(links) = &solution.first_solution {
        println!("{}", board.answer_text(links)?);
    }
    Ok(())
}
```

`Solution::solutions` retains the winning count after the detour check. Use `solution.solutions.min(2)` for the CLI's three categories. `links[y * width + x]` is a bit mask with up = 1, right = 2, down = 4, and left = 8. Zero denotes an unused cell. `board.pair_ids(links)` validates the complete topology and returns the dense pair number of each cell.

A single engine with no timeout runs in the calling process. Auto, deadlines, and `solve_cancellable` use a `numlin-solver` executable. The library looks beside the calling program and then on `PATH`. Set `Options::worker_executable` to supply an explicit binary. For cancellation, share an `AtomicBool` with the thread that requests the stop.

```rust
use numlin_solver::{solve_cancellable, Board, Error, Options, Solution};
use std::sync::atomic::AtomicBool;
use std::time::Duration;

fn run(board: &Board, stop: &AtomicBool) -> Result<Solution, Error> {
    let options = Options { threads: 2, timeout: Some(Duration::from_secs(5)), ..Options::default() };
    solve_cancellable(board, &options, stop)
}
// Another thread can call stop.store(true, Ordering::Relaxed).
```

Cancellation returns `Error::Cancelled`, and a deadline returns `Error::TimedOut`. Both wait for child cleanup. The lower-level `solve_request` runs one engine directly. The CLI's internal `--worker` entry point accepts one newline-terminated JSON `Request` on stdin and writes one JSON reply.

## Tests and benchmarks

```sh
cargo test --release
cargo clippy --release --all-targets -- -D warnings
python3 bench/run.py bench/smoke.txt --threads 2
```

The tests enumerate every legal path combination on seeded 4×4 to 6×6 boards. Set `NUMLIN_REFERENCE_WORKER` to a compatible executable to compare both engines' first solutions and detours as well. The benchmark generator creates original 10×10 to 30×30 boards. The runner writes TSV and Markdown and checks the solution count category across all configurations. [Benchmark instructions](bench/README.md)

## License and credits

This crate uses the MIT license and contains the solver, worker protocol, and board codecs from `numlin_desktop`. The DFS engine comes from `rowscan_dfs`, and the SAT engine comes from the Numberlink fork of `cspuz_core`. [Project license](LICENSE) · [Backend licenses](https://github.com/wand125/cspuz_core/blob/1ce42c5d53bc5d604e09abb7b34aa3596b4bd13d/LICENSE)

The detour search in `src/detour.rs` is a port of `cspuz_solver_backend`'s `find_another_answer`, released under the MIT license, Copyright (c) 2021- semiexp. [Original function](https://github.com/wand125/cspuz_core/blob/1ce42c5d53bc5d604e09abb7b34aa3596b4bd13d/cspuz_solver_backend/src/puzzle/numlin.rs#L133) · [MIT notice](LICENSE)
