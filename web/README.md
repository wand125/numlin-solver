# Numberlink in the browser

A static Numberlink solver with cube-and-conquer and a plain SAT portfolio for boards up to 400 cells. One Web Worker generates balanced row-scan cubes; independent Emscripten SAT instances solve them. The default search uses the native driver's shortcut normalization, strong cube rules and wedge SAT rules. Counts refer to this canonical search, capped at two. A count of one does not enumerate every geometrically distinct unnormalized path.

The Engine selector also offers **clean-room row-scan DFS (rowscan_dfs, MIT)**. It compares all eight directions with a
bounded race, then continues the selected search and counts all its solutions. Workers limits
concurrent race jobs; the continuation uses one worker.

## Build

The page needs two WebAssembly bundles that are not stored in this repository. They are built from the same engine revisions that the command-line solver pins in [`../Cargo.toml`](../Cargo.toml):

| Engine | Source | Revision |
|---|---|---|
| SAT cube-and-conquer | [wand125/cspuz_core](https://github.com/wand125/cspuz_core) (a fork of semiexp/cspuz_core) | `f4914b42b08871b5d0d04fa0d23095a45e2dc6fe` |
| Row-scan DFS | [wand125/rowscan_dfs](https://github.com/wand125/rowscan_dfs) | `ffceba7643fe9fd3d89ca5d6f5cf31d37b004a47` |

Prerequisites: Rust with the `wasm32-unknown-emscripten` target, Emscripten on `PATH`, Python 3. The bundles were last built with emcc 6.0.13. Check out both engines, then run the build script from this directory.

```sh
git clone https://github.com/wand125/cspuz_core ../../cspuz_core
git -C ../../cspuz_core checkout f4914b42b08871b5d0d04fa0d23095a45e2dc6fe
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

Use `./build.sh --sat-only` or `./build.sh --dfs-only` to rebuild one engine and keep the other bundle. Every build uses `nice -n 15` and four Cargo jobs. The DFS step uses rowscan_dfs's `wasm/emcc-link.py` and a `CARGO_TARGET_DIR` under `.cache/`, so it writes nothing into the rowscan_dfs checkout. The SAT step builds inside the cspuz_core checkout's `target/`. Both modules start with 256 MiB of linear memory and a 16 MiB stack. All JS and wasm files in `www/` use relative imports; publish that directory as a unit.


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

The linker wrappers preserve the exports requested by Rust and add `_malloc`, `_free`, `_solve_problem`, `_enumerate_answers_problem`, `_numlin_cubes`, `_numlin_solve_cube`, `_numlin_split_cube`, `_numlin_estimate_cube` for SAT. rowscan_dfs exports `_dfs_solve`, `_dfs_prepare`, `_dfs_resume`, `_malloc` and `_free`. Both wrappers remove `-sSIDE_MODULE=2` and emit `.js` alongside `.wasm`. Each module starts with 256 MiB of linear memory and can grow. There are no pthreads or SharedArrayBuffer requirements.

## Run

```sh
python3 serve.py 8961   # serves www/ with Cache-Control: no-store
```

`python3 -m http.server 8961` from `www/` also works, but browsers then cache `app.js`/`worker.js` heuristically and an updated page can keep running old scripts until a hard reload.

Open <http://localhost:8961/>. All application and worker URLs are relative to the served page; the page needs no COOP/COEP headers. `serve.py` listens on 127.0.0.1 only. Opening `index.html` through `file://` is unsupported. Enter a full puzz.link URL or a bare `p?numlin/...` path, choose workers, then **Solve puzzle**. **Stop** terminates the workers. **Download log** saves the complete native-style log. Puzzle data and runs are not persisted; language and theme preferences are saved.

Advanced options are code constants now: SAT uses `defaults` in `www/scheduler.js` (answer
cap 2), and DFS uses `DFS_OPTIONS` in `www/app.js` (direction `race`, cut `25`, memo bits `24`,
diagonal shortcut off). The page exposes only URL, Workers, Engine, and Solve/Stop; language,
theme, samples and results remain available. Scheduler and wasm option APIs are unchanged.

| Query field | Default | Meaning |
|---|---|---|
| `url` | empty | Full URL or bare path, URL-encoded in queries |
| `threads` (alias `workers`) | min(hardware concurrency, 8) | Worker count; UI allows 1–64 |
| `engine` | sat | `sat` (SAT cube-and-conquer) or `dfs` (Row-scan DFS) |
| `autostart` | false | `1` submits the prefilled form |
| `exit` | false | Accepted automation marker; result is exposed in DOM without closing the tab |
| `name` | numlin | Optional label in the log header |

Advanced query fields are ignored. Empty fields use defaults. For example:

```js
const q = new URLSearchParams({url: puzzleURL, engine: 'dfs', workers: '8', autostart: '1'});
location.href = './?' + q;
```

The first log line records effective options, including the forced cap for short-only. Worker start, completion and steal lines use the native `[start]`, `[progress]`, `[steal]` formats and fixed-edge fingerprints. Estimated work is the sum of estimates of resolved nodes without resolved ancestors divided by the initial total estimate; estimator noise and resplitting can temporarily put it above 100%. `done/total` counts actual completed SAT calls / all allocated non-synthetic task nodes, so cancellation can leave it below 100% after a completed search.

## ABI and scheduler

Each export receives UTF-8 URL pointer/length, then UTF-8 JSON pointer/length. Solve adds `max_answers: usize`; split adds `min_tasks: usize`; estimate adds `probes: usize, seed: u32`. Results point to the existing `SHARED_ARRAY`: four little-endian bytes of JSON byte length followed by JSON bytes. Copy/decode the result before another call. Inputs use `_malloc`/`_free`. Generation's JSON is the options object; other calls use `{edges, next, est, options: {...}}`. The worker refreshes `HEAPU8` after every call because memory growth invalidates old views. Errors are `{error: string}`.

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

The default race compares all eight directions, recommended first, with at most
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
www/scheduler.js                     SAT queue, node settlement, stealing, accounting
www/worker.js                        SAT Emscripten loading and JSON ABI
www/dfs_worker.js, dfs_scheduler.js  Row-scan DFS module, direction race and cancellation
tests/scheduler.test.mjs             deterministic cancellation and race tests
tests/portfolio.test.mjs             plain SAT portfolio layouts
tests/dfs_scheduler.test.mjs         direction queue, cancellation, sliced continuation
tests/boards.txt                     boards used by the tests and the page's samples
```

The Rust side of the SAT ABI is `cspuz_solver_backend/src/numlin_web.rs` and `numlin_json.rs` in cspuz_core. The DFS ABI is the `wasm/` crate of rowscan_dfs.

Run the tests with Node 22 or later after building the bundles. No npm install is needed.

```sh
nice -n 15 node --test tests/*.test.mjs
```

The sample puzzles on the page and the boards in `tests/boards.txt` are generated by this repository's own tools: `o15c` comes from [`../generator/samples/`](../generator/samples/) and the `seed17` boards from [`../bench/boards/`](../bench/boards/). `seed17-20-mixed` has several solutions and takes millions of DFS steps in every direction; the sliced-continuation test uses it and it is not offered as a sample. See [PUZZLES.md](../PUZZLES.md).

## Plain SAT portfolio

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
The page uses the code defaults; advanced query fields remain ignored. With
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
