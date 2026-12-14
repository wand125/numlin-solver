# Numberlink in the browser

**Auto** races cooperative flow SAT and row-scan DFS. The first conclusive result wins,
including a proof of no solutions. SAT counts distinct edge diagrams up to two under
Numberlink shortcut normalization. DFS counts all solutions in its selected direction.
Uniqueness refers to the canonical search. The Engine menu also offers each solver alone,
the original cube scheduler, and a hybrid with plain SAT and row-scan cubes.

## Cooperative search

Each Web Worker loads one single-threaded Emscripten module and builds one persistent
`NumlinSearch`. Worker zero also runs the Rust coordinator, so a budget of seven SAT
workers gives seven searches. The page relays messages and displays progress. There are
no wasm threads, shared buffers or cross-origin isolation requirements.

- `_numlin_coop` accepts the same pointer/length pairs and length-prefixed JSON replies
  as the cube exports. `init` takes the URL, worker ID and options. It returns the
  original SAT encoding fingerprint as a hex string. `start` on worker zero checks
  every fingerprint before sharing any literal numbers.
- A `step` installs new answer blockers before dependent clauses. It returns a yield,
  a model, an exhausted path or a split proposal, along with conflicts and learned
  clauses. A `sync` on worker zero commits the report and returns assignments for
  available workers. The Rust `Pool` deduplicates clauses and keeps a window of
  100,000. Edge projections used to block solutions never expire.
- This uses the native adaptive policy with flow enabled and optional geometric rules
  off. The initial target is eight leaves per SAT worker, or just the root with one
  worker. Split candidates prefer flow thresholds, then edges. The coordinator checks
  a proposed split again before `Partition::divide` keeps one polarity and enqueues
  the other. Completion requires two different answers or exhaustion of every leaf.
- Exports have at most eight literals and LBD four. Workers yield after 512 conflicts.
  With multiple workers, worker zero yields every 128 conflicts to serve peer requests
  more often. These budgets count conflicts, so a slice has no fixed time bound.

`CoopScheduler` in `www/coop_scheduler.js` supports the same constructor callbacks,
`start()`, `tick()`, `active()`, `stop()` and `result` as `Scheduler`. The result includes
`winner: 'coop'`, the first diagram, completed and total leaves, dynamic splits,
shared clauses, imports and conflicts. The work percentage counts completed leaves,
which can have unequal costs. A split can increase the denominator. Stop terminates
all workers, clears delayed starts and ignores late messages. A cooperative worker
error ends the run, including its DFS partner in a hybrid.

## Worker allocation

`PortfolioScheduler` in `www/portfolio.js` is shared by the page and the SDK. Up to
and including 400 cells, it starts DFS and adds SAT after 500 ms if still needed.
Above 400 cells both start immediately. With N workers it reserves one for DFS and
uses N−1 for SAT. With one worker it switches from DFS to SAT after the delay on
small boards and starts SAT directly on larger boards.

Hybrid DFS runs all eight bounded direction trials in a single instance. If the chosen
unfinished trial has been overwritten, it repeats that bounded trial once to recover
the paused search. Standalone DFS retains the original parallel direction race.
The alternative hybrid uses SAT layout B within the same budget, with a plain worker
and up to N−2 independent cube workers. The cube scheduler uses strong row-scan rules
and wedge SAT rules.

## Build

The page needs two WebAssembly bundles that are not stored in this repository. Use a cspuz_core checkout containing the cooperative web driver. The older native-only revision in [`../Cargo.toml`](../Cargo.toml) predates the new export.

| Engine | Source | Revision |
|---|---|---|
| Cooperative and cube SAT | [wand125/cspuz_core](https://github.com/wand125/cspuz_core) (a fork of semiexp/cspuz_core) | `f4914b4` plus `cspuz_solver_backend/src/numlin_coop/web.rs` and its integration |
| Row-scan DFS | [wand125/rowscan_dfs](https://github.com/wand125/rowscan_dfs) | `ffceba7643fe9fd3d89ca5d6f5cf31d37b004a47` |

Prerequisites: Rust with the `wasm32-unknown-emscripten` target, Emscripten on `PATH`, Python 3. The bundles were last built with emcc 6.0.13. Check out both engines, then run the build script from this directory.

```sh
git clone https://github.com/wand125/cspuz_core ../../cspuz_core
test -f ../../cspuz_core/cspuz_solver_backend/src/numlin_coop/web.rs
git -C ../../cspuz_core submodule update --init --recursive
git clone https://github.com/wand125/rowscan_dfs ../../rowscan_dfs
git -C ../../rowscan_dfs checkout ffceba7643fe9fd3d89ca5d6f5cf31d37b004a47
./build.sh
```

`build.sh` looks for the checkouts next to this repository. Set `CSPUZ_CORE_DIR` and `ROWSCAN_DFS_DIR` to use other locations. It writes four files into `www/`:

```text
cspuz_solver_backend.js, cspuz_solver_backend.wasm   SAT engine
dfs_solver.js, dfs_solver.wasm                       Row-scan DFS engine
```

Use `./build.sh --sat-only` or `./build.sh --dfs-only` to rebuild one engine and keep the other bundle. A single-engine build checks only the corresponding source directory. Every build uses `nice -n 15` and four Cargo jobs. The DFS step uses rowscan_dfs's `wasm/emcc-link.py` and a `CARGO_TARGET_DIR` under `.cache/`, so it writes nothing into the rowscan_dfs checkout. The SAT step builds inside the cspuz_core checkout's `target/`. Both modules start with 256 MiB of linear memory and a 16 MiB stack. All JS and wasm files in `www/` use relative imports; publish that directory as a unit.


The native build script can still be used for its original API. The web build uses its own linker wrapper to add Numberlink exports without modifying the native driver, Cargo manifests or existing build configuration. Rust's generated `Glucose_CallCustomPropagator*` exports are retained. A local Emscripten cache is seeded from `em-config CACHE` into `.cache/emscripten`; set `EM_CACHE` to override it. Rebuild after changing either Rust solver. Emscripten's final optimization can take several minutes.

Exact additional Rust/link configuration (set only by `build.sh`):

```text
-C panic=abort
-C link-args=
  -s MODULARIZE=1
  -s EXPORT_ES6=1
  -s ALLOW_MEMORY_GROWTH=1
  -s INITIAL_MEMORY=268435456
  -s STACK_SIZE=16777216
  -s FILESYSTEM=0
  -s ENVIRONMENT=web,worker,node
  -s EXPORTED_RUNTIME_METHODS=HEAPU8
  -sDEFAULT_TO_CXX=1
```

The linker wrappers preserve the exports requested by Rust and add `_malloc`, `_free`, `_solve_problem`, `_enumerate_answers_problem`, `_numlin_cubes`, `_numlin_solve_cube`, `_numlin_split_cube`, `_numlin_estimate_cube` and `_numlin_coop` for SAT. rowscan_dfs exports `_dfs_solve`, `_dfs_prepare`, `_dfs_resume`, `_malloc` and `_free`. Both wrappers remove `-sSIDE_MODULE=2` and emit `.js` alongside `.wasm`. Each module starts with 256 MiB of linear memory and can grow. There are no pthreads or SharedArrayBuffer requirements.

## Run

```sh
python3 serve.py 8961   # serves www/ with Cache-Control: no-store
```

`python3 -m http.server 8961` from `www/` also works, but browsers then cache `app.js`/`worker.js` heuristically and an updated page can keep running old scripts until a hard reload.

Open <http://localhost:8961/>. All application and worker URLs are relative to the served page; the page needs no COOP/COEP headers. `serve.py` listens on 127.0.0.1 only. Opening `index.html` through `file://` is unsupported. Enter a full puzz.link URL or a bare `p?numlin/...` path, choose workers, then **Solve puzzle**. **Stop** terminates the workers. **Download log** saves the complete native-style log. Puzzle data and runs are not persisted; language and theme preferences are saved.

Advanced options use `coopDefaults` in `www/coop_scheduler.js`, `defaults` in `www/scheduler.js`
(answer cap 2), and `DFS_OPTIONS` in `www/portfolio.js` (direction `race`, cut `25`, memo bits `24`,
diagonal shortcut off). The page exposes only URL, Workers, Engine, and Solve/Stop; language,
theme, samples and results remain available. Scheduler and wasm option APIs are unchanged.

| Query field | Default | Meaning |
|---|---|---|
| `url` | empty | Full URL or bare path, URL-encoded in queries |
| `threads` (alias `workers`) | min(hardware concurrency, 8) | Worker count; UI allows 1–64 |
| `engine` | portfolio | `portfolio` (Auto), `coop` (cooperative SAT), `sat` (cube scheduler), `dfs` or `portfolio-old` (plain + cubes + DFS) |
| `autostart` | false | `1` submits the prefilled form |
| `exit` | false | Accepted automation marker; result is exposed in DOM without closing the tab |
| `name` | numlin | Optional label in the log header |

Advanced query fields are ignored. Empty fields use defaults. For example:

```js
const q = new URLSearchParams({url: puzzleURL, engine: 'dfs', workers: '8', autostart: '1'});
location.href = './?' + q;
```

In cube mode the first log line records effective options, including the forced cap for short-only. Worker start, completion and steal lines use the native `[start]`, `[progress]`, `[steal]` formats and fixed-edge fingerprints. Estimated work is the sum of estimates of resolved nodes without resolved ancestors divided by the initial total estimate; estimator noise and resplitting can temporarily put it above 100%. `done/total` counts actual completed SAT calls / all allocated non-synthetic task nodes, so cancellation can leave it below 100% after a completed search.

## Cube and DFS schedulers

Each cube export receives UTF-8 URL pointer/length, then UTF-8 JSON pointer/length. Solve adds `max_answers: usize`; split adds `min_tasks: usize`; estimate adds `probes: usize, seed: u32`. Results point to the existing `SHARED_ARRAY`: four little-endian bytes of JSON byte length followed by JSON bytes. Copy/decode the result before another call. Inputs use `_malloc`/`_free`. Generation's JSON is the options object; other calls use `{edges, next, est, options: {...}}`. The worker refreshes `HEAPU8` after every call because memory growth invalidates old views. Errors are `{error: string}`.

Generation preserves the logical worker count in the balancing threshold while executing all estimates inline on wasm. Independent score seeds and thresholds match the native score pass. Full-cover starts from an unrestricted SAT root as native does. Short-only also starts from a root and its split API returns `unsplittable`: the row-scan generator's completed-solution counter cannot distinguish short solutions, so these are counted only by SAT. Full-cover splits use full-cover cube options.

The scheduler maintains parent/child nodes. A stolen parent keeps solving while another worker splits it and solves descendants. Whichever finishes first settles the node; its redundant workers are terminated and fresh instances spawned. Resolved descendants under a resolved ancestor are excluded from answer recounting. Solutions completed while generating or splitting are retained, including zero-child splits. Worker generations and job tokens reject replies from terminated instances. With `short_only`, the capped existence result is reported instead of a uniqueness claim.

Row-scan DFS exports `dfs_solve(url_ptr, url_len, opts_ptr, opts_len)` with the same
length-prefixed JSON reply convention. The reply buffer belongs to the module and remains valid
until the next call; only input allocations are freed by JS. Invalid URLs, JSON and option values
return `{error: string}`. The extra `dfs_prepare` export reads the recommended direction before
the scheduler dispatches work. `value_map[n-1]` gives the original puzz.link label for pair `n`.
URL labels are remapped in increasing order; rowscan_dfs supports dimensions 1–64 and at most
254 pairs. The solver source is MIT licensed; the published bundle includes the notice in
[`www/rowscan_dfs-LICENSE.txt`](www/rowscan_dfs-LICENSE.txt).

The standalone DFS race compares all eight directions, recommended first, with at most
min(Workers, 8) concurrent jobs. Each paused candidate retains its wasm instance until
selection. The race prefers finished candidates with the fewest steps, otherwise the smallest
estimated total; ties prefer the recommended direction, then the lowest index. Other workers
are terminated and an unfinished winner resumes in budgeted slices. The first slice uses
max(race budget, 200,000) branch steps; slices under 250 ms double the budget (up to
50,000,000), and slices over 1,000 ms halve it (down to 100,000). The worker table and status
show the latest continuation progress and estimated total steps. This is a coarse
binary-fraction estimate of the search tree, can be far off, and is not a time estimate.
`DFSScheduler.progress()` and `.estTotal()` return null until the first continuation report;
`slice_steps` overrides the first slice for tests. Fixed and recommended directions still use
one unbudgeted call. Continuation logs are limited to one update every 10 seconds.
`wall_ms` includes module
load, race and continuation. Sum of times measures solver jobs, including cancelled jobs'
running time, rather than operating-system CPU time. The scheduler API also retains fixed,
recommended, and first-finish `all` modes for callers using options directly.

The worker's `resume` message accepts a positive integer `budget` for `_dfs_resume_budget`;
omitting it (or passing a nonpositive/noninteger value) keeps the unbudgeted `_dfs_resume` ABI.
`tests/dfs_scheduler.test.mjs` checks adaptive budgets and compares sliced and unbudgeted
continuations using worker threads and the shipped wasm, including monotone progress and
identical final steps, solution count and answer.

## Files and tests

```text
build.sh, tools/emcc_wrapper.py      wasm build and linker exports
serve.py                             static server with Cache-Control: no-store
www/index.html, style.css            page and responsive styles
www/app.js, answer.js                query options, UI, answer diagram, downloadable log
www/coop_scheduler.js                Cooperative SAT worker lifecycle and message routing
www/portfolio.js                     Hybrid policy, worker budget and delayed SAT
www/scheduler.js                     SAT queue, node settlement, stealing, accounting
www/worker.js                        SAT Emscripten loading and JSON ABI
www/dfs_worker.js, dfs_scheduler.js  Row-scan DFS module, direction race and cancellation
tests/coop_scheduler.test.mjs        Real wasm, partition, sharing, cancellation, hybrid timing
tests/scheduler.test.mjs             deterministic cancellation and race tests
tests/portfolio.test.mjs             plain SAT portfolio layouts
tests/dfs_scheduler.test.mjs         direction queue, cancellation, sliced continuation
tests/boards.txt                     boards used by the tests and the page's samples
```

The Rust SAT ABI lives under `cspuz_solver_backend/src/` in `numlin_coop/web.rs`, `numlin_web.rs` and `numlin_json.rs`. The DFS ABI is the `wasm/` crate of rowscan_dfs.

Run the tests with Node 22 or later after building the bundles. No npm install is needed.

```sh
nice -n 15 node --test tests/*.test.mjs
```

The sample puzzles on the page and the boards in `tests/boards.txt` are generated by this repository's own tools: `o15c` comes from [`../generator/samples/`](../generator/samples/) and the `seed17` boards from [`../bench/boards/`](../bench/boards/). `seed17-20-mixed` has several solutions and takes millions of DFS steps in every direction; the sliced-continuation test uses it and it is not offered as a sample. See [PUZZLES.md](../PUZZLES.md).

## Standalone cube scheduler and plain SAT

`PORTFOLIO` and `LAYOUTS` in `www/scheduler.js` keep the layout settings together:
A uses N cube workers, B uses N−1 cube workers and one plain worker, and C uses N cube
workers plus one plain worker. N is the Workers setting (default min(hardwareConcurrency, 8)).
For N=1, B runs only plain SAT. The generation balance still uses logical N, preserving
identical cubes when comparing layouts. The default `layout: 'auto'` chooses C with immediate
plain SAT for `width * height <= PLAIN_RACE_MAX_CELLS` (400, including 20×20), and A for larger
boards. This keeps the measured small-board benefit without adding a worker on hard 25×25 boards.
`plain_start: 'after_generation'` can defer an explicitly selected portfolio.

Callers can force a portfolio with `new Scheduler({..., options: {portfolio: 'C'}})`
(the existing `layout: 'C'` option also works).
The page uses these defaults in `sat` mode. Advanced query fields remain ignored. With
`plain_start: 'immediate'`, plain SAT starts at `start()` alongside generation and calls the
same `numlin_solve_cube` ABI with
`{edges: [], next: 0, est: 0}`, the same options, and the same answer cap. It retains
canonical shortcut normalization and wedge rules. The prebuilt wasm already supports
this unrestricted root and returns its diagram; no engine rebuild is required.

The first definitive verdict wins, including zero answers. Results include `winner`
(`plain` or `cubes`), `plain_ms` and `cube_ms` (null when that side did not finish),
`cube_workers`, and `worker_count`. These times include loading and are measured from
scheduler start. A plain winner supplies its own diagram, replacing any earlier cube
preview. `cpu_ms` continues to mean the sum of cube job times. `[plain]` log lines record
start, completion, cancellation or failure. Stop terminates both sides; a failure on one
side leaves the other running, and an error result requires both available sides to fail.

`plain_start: 'after_generation'` defers the plain worker until generation completes.
`measure_cube: true` is a measurement option: after a plain verdict the cube workers
continue until their own verdict. `wall_ms` still records the first verdict and
`measurement_ms` records total observation time. Normal runs cancel the losing side.

## Hybrid measurements

One run per configuration and board on a shared Linux host with Node.js 24.19
worker threads. Each pair ran the old hybrid first, immediately followed by the
cooperative hybrid. Both used eight workers in total. The old mix was one DFS,
one plain SAT and six row-scan cube SAT workers. The new mix was one DFS and
seven cooperative SAT workers including the coordinator. Times include module
loading, direction selection and the small-board delay. Load is the one-minute
load average at start and finish. All 22 runs returned one solution and the
two edge diagrams matched on each board.

| Board | Size | Old s | Old winner | Old load | New s | New winner | New load |
|---|---|---:|---|---|---:|---|---|
| p10157 | 20×20 | 7.68 | Plain | 33.35→34.21 | 3.14 | Cooperative | 34.21→34.21 |
| p2592 | 20×20 | 11.48 | Plain | 34.21→35.55 | 3.31 | Cooperative | 35.55→35.55 |
| p8740 | 20×20 | 15.84 | Plain | 35.55→35.27 | 4.16 | Cooperative | 35.27→35.27 |
| p16287 | 23×23 | 8.28 | Plain | 35.27→34.46 | 6.05 | Cooperative | 34.46→34.91 |
| p111581 | 36×20 | 12.54 | Plain | 34.91→35.52 | 11.23 | Cooperative | 35.52→35.60 |
| p7933 | 20×20 | 26.64 | Cubes | 35.60→36.51 | 9.11 | Cooperative | 36.51→37.43 |
| pp26_nl27 | 25×25 | 26.14 | Plain | 37.43→37.63 | 13.03 | Cooperative | 37.63→37.31 |
| p10504 | 25×25 | 50.00 | DFS | 37.31→35.54 | 56.29 | DFS | 35.54→36.20 |
| p113136 | 25×25 | 135.19 | Cubes | 36.20→40.46 | 30.33 | Cooperative | 40.46→38.46 |
| p2593 | 25×25 | 121.56 | Plain | 38.46→36.96 | 47.78 | Cooperative | 36.96→36.86 |
| p5242 | 36×20 | 450.38 | DFS | 36.86→32.53 | 145.69 | Cooperative | 32.53→24.69 |

The cooperative hybrid finished faster on ten of eleven boards. The geometric
mean speedup was 2.29×. On the seven boards previously won by plain SAT, it
was 2.20×, with improvements on all seven. This is the reason for the new Auto
policy. DFS still won p10504 in both mixes, with 12.6% longer elapsed time in
the new mix. On p5242 the cooperative search grew from 56 to 58 leaves, and
host load fell substantially during that run. With a single pair per board,
small differences may reflect contention. These figures measure the complete
policy change, including the different SAT rules and splitting strategy.

### Coordinator budget

With DFS disabled and eight cooperative workers, the table compares the native
adaptive driver with two wasm conflict budgets for worker zero. Other workers
always used 512. Each cell shows seconds and the one-minute load at start and
finish. Each board ran once per configuration, from left to right.

| Board | Native | Wasm, 128 | Wasm, 512 |
|---|---:|---:|---:|
| p10157 | 1.234 (24.81→24.81) | 2.57 (24.81→25.54) | 2.99 (25.54→25.90) |
| p2592 | 1.875 (25.90→25.90) | 2.18 (25.90→26.31) | 2.57 (26.31→26.31) |
| p7933 | 4.677 (26.05→26.68) | 6.47 (26.68→27.89) | 6.00 (27.89→27.74) |
| pp26_nl27 | 7.272 (27.68→27.18) | 9.42 (27.18→26.98) | 16.61 (26.98→27.86) |

The shorter slice won on three boards. Its geometric mean elapsed time was
0.82× that of 512 and 1.44× native. Worker zero therefore uses 128 while
serving peers and 512 when running alone.

### Long cooperative run

On p105079 (26×26), eight cooperative SAT workers proved one solution in
1,146.13 s in a single run with a 3,600 s limit. The initial 64 leaves grew
to 94 through 30 further splits. The one-minute host load fell from 27.89 to
15.78. There was no concurrent DFS search in this run.
