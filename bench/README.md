# Numberlink benchmarks

All boards here are original. The 5×4 puzzle in `smoke.txt` exercises the complete runner and the detour check. From the repository root, run one small matrix with two search threads.

```sh
cargo build --release --locked
RAYON_NUM_THREADS=2 nice -n 10 python3 bench/run.py bench/smoke.txt --threads 2
```

## Generate a corpus

```sh
python3 bench/generate.py --sizes 10 20 30 --seeds 17 29 --out-dir bench/generated
```

Each size (10 through 30) and seed produces three framed text files. The filenames contain the dimensions, seed and family. With no arguments the generator reproduces the nine files shipped in `bench/boards/`, using sizes 10, 20 and 30 and seed 17. The example writes a separate corpus under `bench/generated/`.

- **mixed** starts from a serpentine Hamiltonian path. A seeded backbite move connects an end to a neighboring cell and reverses the intervening section, preserving a single path through the grid. Random cuts divide the path into pieces. The two ends of each piece become a numbered pair. The original routing proves the board is solvable. Its uniqueness is determined by the solvers.
- **unique** cuts the serpentine path into straight pieces within each lane. The minimum lengths of all the paths together occupy the entire grid. Each pair lies on a single row or column, so every path must follow its unique straight route.
- **detour** leaves two neighboring cells empty at the end of the final lane. The adjacent lane's edge can be routed through those cells. All paths start straight, and only two spare cells are available. This gives one canonical solution and a second routing around that edge.

The seed also selects the orientation. The generator produces the same text for the same arguments and Python version.

## Run and compare

On the measurement machine, choose the thread counts and per-solve time limit. Run the script once per matrix. Each combination runs sequentially in a fresh CLI process.

```sh
python3 bench/run.py bench/generated --threads 1 2 4 --timeout 300 --out-dir bench/results
```

Positional arguments accept individual files and directories of `.txt` boards. The default input is `bench/boards/`. Pass `--solver PATH` to select a different executable. The default is the release binary in `target/release/`. The default thread list contains 2, and the default has no timeout.

The default engine list is `auto dfs sat`. Pass `--engines auto dfs sat flow` to include cooperative flow SAT, which reports `sat` as its winner. With one thread, `auto` runs only whole-board SAT.

`results.tsv` and `results.md` contain the requested engine, thread count, solution count category (0, 1, or 2 for multiple), uniqueness, winning engine and status. `elapsed_seconds` comes from the winning engine. `wall_seconds` includes CLI startup and worker cleanup. The runner compares the count for every completed combination on each board. Disagreement, a worker error, or a timeout is recorded in both reports and makes the script exit with status 1. Timings depend on the machine and build.
