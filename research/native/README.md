# numlin_native

An experimental, dependency-free Numberlink solver in Rust 2021: conflict-driven clause learning (CDCL) over grid edges, with the Numberlink rules implemented as native propagators instead of a CNF encoding. It was written to find out whether such a solver can beat a SAT solver that runs the same rules through a general propagator interface. It does not, and work on it has stopped. See [Status](#status). For everyday solving use the [solver at the repository root](../../README.md).

Build with `cargo build --release`. The release profile uses fat LTO, one codegen unit, `debug = 1` symbols, and abort-on-panic.


```sh
target/release/numlin_native --stats 'https://puzz.link/p?numlin/9/9/g12i345g63o2h7g5v4r8j6q1h7i8'
target/release/numlin_native --full-cover --max 5 URL
target/release/numlin_native --short-only -j 8 URL
```

Use `--help` for arguments. `--time-limit SECONDS` is an additional cooperative
deadline: an incomplete run exits with status 3, and a timed-out short-only query
prints `unknown`, never `no`. Exit 2 denotes an argument error. A capped count is
not a proof that all solutions were enumerated; `--stats` prints `complete`.

## Counting semantics

`--full-cover` requires every non-clue cell to have degree two and retains exactly
numlin_v2's and the SAT model's unconditional U-turn and L-shape canonicalization. This reference-compatible
choice is intentional: count agreement is the pipeline contract. A full-cover path
with a U-turn also admits a short-circuit solution, so such inputs are rejected by
the intended pipeline. `--full-cover-exact` instead counts unrestricted full-cover
edge assignments and disables all shortening rules. For `1 1 / . .` on a 2x2 board,
reference-compatible full-cover has zero solutions and exact full-cover has one.

Default and short-only modes additionally include the SAT `PathPropagator` straight
shortcut rule. It is additional canonicalization: on generated seed1009 and seed1025,
U-turn/L-shape alone give 13 and 9, while SAT gives 6 and 2. `--explicit-only` exposes
the explicit geometric model; `--shortcuts` enables SAT compatibility explicitly.
Optional diag/wedge rules remain off for reference-count verification. Full-cover
modes disable shortcuts and optional rules, as the SAT model does.

## State and undo

One byte per grid edge stores Unknown, Line, or NoLine. Horizontal/vertical maps
translate geometric indices to a single row-major edge array (right then down
at each cell). Each cell has four fixed adjacency slots. Missing border neighbors
point to a permanent NoLine sentinel; propagation needs no coordinate boundary
tests. This is sentinel padding of adjacency, rather than a rectangular padded
cell allocation. Rust's safe array access is retained.

Cells store line degree and unknown count. An undoable, union-by-size forest
represents line segments, without path compression. Roots store cell count, clue
count, up to two open endpoints, and a linked-list tail for segment membership.
A fresh non-clue singleton has the same cell in both endpoint slots; joining an
edge consumes one slot at each end. A clue singleton has one slot. A member list
allows label changes to schedule the entire affected segment. A union schedules
the smaller component; it also schedules the larger component if its domain shrinks.

Every root has a flat bitset of possible actual clue values. Bitsets have as many
64-bit words as needed; clue zero is a real clue, distinct from absence. All
clue values are remapped densely. A trail records edge assignments, merges, and
old domain words. An edge undo restores both degree counters and unknown counts;
a merge undo restores one parent, the root summary, and one membership-list link.
There is no state cloning during search. Activities and saved phases intentionally
survive undo. Worklists are cleared on undo; each decision starts at a fixpoint.

## Propagation and soundness

* **Degree.** Clues require exactly one line. In full-cover mode other cells
  require two. Otherwise other cells permit zero or two. Too many lines or too
  few remaining edges is a conflict; reaching the upper bound forbids remaining
  edges; reaching the required sum forces remaining edges. A non-clue with no
  lines and fewer than two unknowns cannot be used, so those edges are forbidden.
  These are the direct consequences of the allowed degree sets.
* **Cycles and clue matching.** A line cannot join vertices of the same segment:
  the existing unique segment path plus that edge would form a cycle. A line
  intersects the two segments' label domains; an empty intersection conflicts.
  Clue singleton domains contain only their own label, so different clues cannot
  be joined. Unknown edges within a root or between disjoint domains become
  NoLine for the same reasons. An incomplete closed segment has a degree-one
  non-clue endpoint with no unknown exit, so the degree propagator rejects it.
  Two distinct closed segments containing the two clues of a value are rejected
  by this same endpoint condition.
* **U-turn.** For each 2x2 square, four negative ternary clauses forbid each
  possible triple of its four perimeter edges. These clauses express exactly
  “at most two lines”, with unit propagation and conflict detection.
* **L-shape.** The two orientations and boundary cases are transcribed from
  `build_model` in the SAT source. A forbidden boundary bend is a negative binary
  clause. Each interior implication `(a & b) -> (c & d)` becomes the two clauses
  `!a | !b | c` and `!a | !b | d`. The opposite corner's clue presence controls
  whether clauses exist. Clauses are scheduled only by incident changed edges.
* **Straight shortcuts (SAT compatibility).** In each row and column, consecutive
  definitely traversed cells separated only by definitely unused cells cannot
  carry the same path label. For adjacent traversed cells the restriction applies
  when their joining edge is NoLine. Unknown traversal status interrupts the scan.
  Clues and articulation vertices forced to be used count as traversed even before
  their first line is decided.
  Each affected cell checks its nearest traversed neighbors across definitely unused
  cells in its row/column; there are no full-board scans during search.
  Two cells already in the same root conflict. Otherwise singleton labels are
  removed from the opposite root's domain, scheduling its members. This is an
  extra canonicalization, sound for the reference model, not for unrestricted
  Numberlink counts. Adjacent cases are also propagated locally.
* **Potential connectivity.** During root preprocessing,
  propagate label bitsets from one terminal of every pair through Line or Unknown
  edges and compatible domains. The other terminal must be reached. Every used
  root can retain only labels that reach it. This graph overapproximates every
  future legal path, so eliminating unreachable labels cannot remove a solution.
  A root with an empty domain conflicts if it must be used; an optional singleton
  may instead become unused, and domain-disjointness forbids its edges. This check
  runs once per initialized cube; subsequent propagation is local.
  Omitting repeated global checks changes pruning strength, not correctness.
* **Bridges.** Removing a bridge of the candidate graph separates the board.
  The XOR of terminal labels on one side identifies pairs which must cross it.
  No split pair forbids the bridge; one requires it; two or more conflict because
  an edge can carry only one path. A component with an unpaired terminal conflicts.
  These deductions apply to both full-cover and ordinary Numberlink semantics.
* **Articulation vertices.** A DFS subtree separated from the rest by one vertex
  can have at most one odd terminal label: every split pair must pass through
  that same vertex, which can carry only one path. If exactly one label is odd,
  the articulation vertex must be used and its segment domain is intersected
  with that label. These forced-use flags are trailed too.
* **Degree circulation.** On the bipartite grid, unknown edges become unit-capacity
  arcs from black cells to white cells. Bounds on source/black and white/sink
  arcs express remaining degree requirements. An optional untouched non-clue is
  relaxed from `{0,2}` to `[0,2]`. An infeasible lower-bound circulation therefore
  proves a conflict. After finding a feasible circulation, an edge can change
  only on a residual directed cycle. Endpoints in different residual strongly
  connected components force its current flow value. Relaxation makes every
  such forced value sound for the original degree constraints as well.
* **Short-only.** If every non-clue already has a line, no completion can leave
  one unused. A trailed-by-inverse-updates candidate counter maintains this check
  in O(1), including forced-use flags. An unknown-edge counter detects complete
  assignments in O(1).
* **Completion.** Every active finite component has maximum degree two and no
  cycle. Its two degree-one endpoints must be clues; intersected domains make
  them equal. Thus satisfying the local constraints at a complete assignment
  proves the complete path semantics; unused cells remain isolated.

`--rules wedge` installs the same negative clauses as `rules.rs`, including its
50,000-clause cap and clue-presence wedge limits. `--rules diag` checks all four
orientations: an unused corner with two traversed neighboring vertices on the
same path requires the two edges through the opposite corner. At completion all
traversed vertices have fixed actual labels, making this exactly the SAT rule.
These flags intentionally change canonical counts and remain off by default.
Other optional jyokun rules (`c1,e1,cut,g2`) are not implemented and are rejected.


## Conflict-driven search

The default search retains learned clauses.

Edges still use their three-state byte. `levels` and `reasons` describe each assigned
variable; `assigned` is the chronological assignment trail, `trail_lim` stores the
native undo mark at the start of each decision level, and `qhead` consumes the
assignment trail. Undo restores degrees, segments, domains, label proofs and reason
storage together. An indexed heap selects any unknown edge by VSIDS, with row-major
ties. `--active-edges` restores the earlier restriction to edges adjacent to used
cells for comparison. Saved phase starts at NoLine and survives undo and restarts.

Native reasons are explicit lists of true antecedent literals, stored as ranges in
one append-only arena. Undo truncates the arena at each assignment's saved mark.
Clause implications instead hold a clause index; clause compaction remaps every
live reason. Debug assertions require antecedents to be assigned before the implied
literal. Root facts are implicit, including a worker's fixed cube and deductions
proved at level zero. Segment bitsets contain actual Line edges rather than decision
levels. The old dependency-bitset algorithm remains in `--chronological` mode.

Every propagation rule supplies these explanations:

* Degree uses the other assigned incident edges and any Boolean label fact proving
  that a cell must be used. A clue or unconditional preprocessing flag is a root fact.
* U-turn, L-shape and optional wedge use the other false literals of their original
  clause. Exact full-cover installs none of these shortening clauses.
* A cycle uses the existing segment's Line edges and the attempted edge. A label
  mismatch or disjoint-domain inference uses both segments' Line edges plus an
  exclusion proof for each label absent on one side. Clues themselves are root facts.
* Each domain exclusion has its own historical proof. A union copies newly inherited
  exclusions, and its Line edges establish connectivity to their original cells.
  Domain and proof undo are synchronized.
* Straight shortcuts include segment connectivity, the proof of singleton labels
  when used, endpoint incident assignments proving use, and the assigned incident
  edges of all unused intervening cells. Adjacent cases include the NoLine joining
  edge. A disjoint pair or a pair without a singleton needs no new domain deduction,
  so it does not construct an unused explanation.
* Optional diagonal deductions conservatively use all current assigned facts.
  Short-only conflicts include incident assignments or label facts proving every
  non-clue cell used. Graph/flow preprocessing runs only at level zero.

1UIP analysis resolves the latest seen assignment until one current-conflict-level
literal remains. Native conflicts can concern an earlier level, so analysis uses
the highest level actually present in the conflict. Recursive `litRedundant`
minimization uses the Glucose 32-bit abstract-level filter, with failed traversals
rolling back their temporary seen marks. LBD counts distinct levels after
minimization. The asserting literal is first; the highest remaining level's literal
is second. Analysis bumps every non-root variable it visits, with fixed VSIDS decay
0.95 and rescaling at 1e100. Clause activity decays by 0.999 and rescales at 1e20.
The implementation follows the local Glucose `analyze`, `litRedundant`,
`cancelUntil`, activity and reduction routines; its license notice is preserved in
[GLUCOSE-LICENCE](GLUCOSE-LICENCE).

After undo to the asserting level, a unit learned clause becomes a permanent root
assignment. Other clauses are allocated, attached with two watched literals, and
used as the asserting assignment's reason. Original geometric clauses use the same
watch lists. A false watch moves to a non-false literal, implies the other watch,
or reports a conflict. Watch lists compact in place and retain capacity. The assignment trail drives watch processing; affected-cell
worklists run native rules to a fixpoint between events. The default processes the
watch event first; `--native-first` reverses the order. Both are measured.

The learned database is first reduced after 2,000 conflicts. It uses Glucose's
product schedule: set the next epoch to `conflicts / base + 1`, increment `base`
by 300, then trigger at `epoch * base`. With no delayed reductions the initial
thresholds are 2,000, 4,600, 7,800 and 11,600. Clauses are ranked by decreasing LBD, then increasing
activity; the worse half is eligible for deletion. Binary clauses, LBD <= 2 clauses,
and all locked reasons are protected. Root simplification removes satisfied unlocked
clauses when the root trail grows. Compaction frees deleted literal vectors and
rebuilds watches, so deleted clauses do not accumulate indefinitely.

Glucose-style restarts compare the recent 50-conflict LBD mean, scaled by K=0.8,
with the global mean. After 10,000 conflicts, a 5,000-conflict trail-size queue blocks a restart when the
current trail exceeds R=1.4 times its mean. Both queues maintain rolling sums. Learned clauses, activities and saved
phases survive. `--no-restarts` disables restarts. Unlike the old search, CDCL
restarts remain enabled during enumeration: each completed solution gets a retained
clause containing the negation of every assigned edge. That clause removes exactly
that edge model, including all auxiliary-label extensions. Counts therefore cannot
repeat after a restart. `--chronological` uses the earlier recursive
chronological enumerator as an independent search comparison.

The required edge-only explanation implementation was measured first. Because its
latency on a 15×15 reference board missed the target, `--label-literals` also implements a Boolean atom
“cell c has label k” for each actual label. Negative atoms represent label exclusions;
positive atoms imply use and a singleton domain. Atoms have their own trail levels,
reasons and watches, and learned clauses can assert them back into native domains.
They are implied variables; branching still selects edges. On a finished solution,
used cells carry their path label and unused cells have every label atom false.
This adds no edge models. Proofs of forced use are retained and undone with the
atom. Segment connectivity explains transporting a cell's exclusion to its root.
The final default uses these atoms because it meets the decision bound on that board with
the corrected Glucose schedule. `--edge-label-reasons` selects edge expansion for
comparison; it has lower propagation cost but misses that decision bound. Neither
representation meets the final latency target.

`--check-learnts` enumerates all solutions independently on boards no larger than
4x4 and asserts that every learned clause is satisfied by every remaining model.
The oracle enumerates disjoint simple paths and applies geometric formulas directly;
it shares no segment, propagation, watch, analysis or undo code. Before any solution
blocker the check is against every problem solution. After a blocker, the returned
model is removed from the oracle set: subsequent clauses are implied by the problem
plus those blockers. A cube's oracle models are restricted to its fixed prefix.
Both label representations, both propagation orders, and compatible/exact full-cover
are covered by fixtures. Optional diag/wedge combinations are rejected by this debug
flag because that oracle covers the core semantics.

Soundness follows by induction on the implication trail and resolution: complete
native explanations and existing clauses imply each assignment, and resolving and
minimizing them yields an implied clause. Root assignments remain fixed, and a
backjump discards only assignments above the learned asserting level. Restarts
remove assignments but retain their learned constraints. Blockers exclude only
already counted models. Exact full-cover cannot acquire a shortening reason because
its model never installs those constraints and native shortening rules are disabled.

`-j N` retains disjoint decision-prefix cubes, targeting 8*N tasks and taking the
largest remaining cubes first. Workers own their entire CDCL state and learned
database; clauses are not shared between cubes because root assumptions differ.
Atomic count/cancellation enforces the global cap. There is no work stealing after
queue exhaustion.

`--stats` reports learned counts, total and average learned length, average native
antecedent length, the LBD histogram (index = LBD), live/peak learned DB, reductions,
deletions and restarts. Unit learned clauses count in the learning totals but do
not allocate a DB entry. DB counts in parallel runs sum the final/peak counts of every cube solve,
including databases freed when a cube finished. These sums are not simultaneous
process memory or live-clause high-water marks. Original clauses and
solution blockers are excluded from learned DB counts. Chronological mode does
not populate CDCL reason/learning statistics.

## Status

Development stopped on 2026-11-04. On a 15×15 reference board that needs tens of thousands of decisions, three routes compare as follows (one thread, answer cap 2).

| Route | Decisions | Time per decision | Time |
|---|---:|---:|---:|
| CSP encoding with a path propagator in a SAT solver ([cspuz_core](https://github.com/wand125/cspuz_core)) | 17,782 | 13–22 µs | 0.24–0.54 s |
| This crate | 51,417 | 22.5 µs | 1.16 s |
| Glucose with these native rules as an external propagator | 23,561 | 59 µs | 1.70 s |

- Clause learning is essential. Without it the same SAT solver does not finish an easier 15×15 board in 30 minutes that it otherwise solves in 0.42 s. Adding learning here brought the search tree to within three times the SAT solver's.
- The remaining gap is propagation cost. About 70% of the profile is the native rules: building reasons 25%, label domains 21%, straight shortcuts 10%, degree 10%. A SAT solver's clause propagation costs about 136 ns per step, which is cheaper than evaluating a rule in code and assembling its reason. Two independent implementations reached the same conclusion.
- Practical speed comes from the parallel SAT cube-and-conquer driver in cspuz_core and from [rowscan_dfs](https://github.com/wand125/rowscan_dfs). The solver at the repository root runs both.

The measured boards are not part of this repository. See [PUZZLES.md](../../PUZZLES.md).

## Tests

```sh
cargo test
cargo test --release -- --ignored randomized_200
```

`tests/oracle.rs` contains an independent brute-force enumerator that shares no code with the solver. It checks every mode on exhaustive small boards, on the 40 boards in `generated_instances.txt`, and on 200 random boards of 6×6 to 9×9 in the ignored test. `generated_instances.txt` lists boards of 9×9 to 13×13 produced from integer seeds by a random generator written for this project.

## Credits

- `src/urls.rs` and `src/grid.rs` derive from [semiexp/numlin_v2](https://github.com/semiexp/numlin_v2) (MIT). Clue-zero decoding was added and an unused grid constructor removed.
- The conflict analysis, clause database reduction and restart schedule follow [Glucose](https://github.com/audemard/glucose). Its license notice is in [GLUCOSE-LICENCE](GLUCOSE-LICENCE).
- Everything else is covered by the [MIT license](../../LICENSE) at the repository root. See [THIRD_PARTY.md](../../THIRD_PARTY.md).
