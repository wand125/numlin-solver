# Third-party code

This repository is released under the [MIT license](LICENSE). It builds on the following work by others. Thank you to their authors.

| Work | Author | License | How it is used here |
|---|---|---|---|
| [cspuz_core](https://github.com/semiexp/cspuz_core) | semiexp | MIT | The SAT engine. The solver depends on the fork [wand125/cspuz_core](https://github.com/wand125/cspuz_core), which adds Numberlink options and a cube-and-conquer driver. `src/detour.rs` is a port of `find_another_answer` from `cspuz_solver_backend`, and `generator/check.py` follows the same test ([notice](generator/LICENSE.detour)). |
| [numlin_v2](https://github.com/semiexp/numlin_v2) | semiexp | MIT | `research/native/src/urls.rs` and `grid.rs` derive from its URL decoder and grid type. |
| [puzrs](https://github.com/semiexp/puzrs) | semiexp | MIT | `generator/puzrs/numberlink-generator.patch` is a patch against its Numberlink generator. puzrs itself is not redistributed here. |
| [Glucose](https://github.com/audemard/glucose) | Gilles Audemard, Laurent Simon (based on MiniSat by Niklas Eén and Niklas Sörensson) | MIT for the single-core sources; see the [notice](research/native/GLUCOSE-LICENCE) | cspuz_core uses it as a SAT backend. The conflict analysis, clause database reduction and restart schedule in `research/native` follow its routines. |
| [rowscan_dfs](https://github.com/wand125/rowscan_dfs) | wand125 | MIT | The DFS engine, kept in its own repository because the cspuz_core fork also depends on it. |

The browser page in `web/` loads WebAssembly bundles built from cspuz_core (with Glucose) and rowscan_dfs. The bundles are not stored in this repository. If you publish a build, ship the license notices of those projects with it; `web/www/rowscan_dfs-LICENSE.txt` is the one for rowscan_dfs.
