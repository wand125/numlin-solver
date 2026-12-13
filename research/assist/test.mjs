// node research/assist/test.mjs
// Checks the assist rules on the seeded boards in boards/ and then runs the depth experiments on them.
import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { mkdtempSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import "./assist.js";
import { readBoards, pathsOf, settle, answers } from "./boards.mjs";

const assist = globalThis.NumlinAssist;
const here = fileURLToPath(new URL(".", import.meta.url));
const cases = [];
for (const name of ["gen10-seed1", "gen15-seed1", "gen15-sparse-seed1"]) {
  readBoards(join(here, "boards", name + ".txt")).forEach((p, i) => {
    const id = `${name}#${i + 1}`, total = p.w * p.h - p.pairs;
    // 1. exactly one answer that uses every cell (the generator's claim), found with the rules as the propagator
    const all = answers(p, assist);
    assert.equal(all.length, 1, id + ": expected exactly one full-cover answer");
    const answer = all[0], paths = pathsOf(p, answer);
    assert.equal(paths.reduce((a, x) => a + x.length, 0), p.w * p.h, id + ": a cell is unused");
    // 2. everything the rules and one-step assumptions decide from the empty board agrees with that answer
    const lines = new Set(), crosses = new Set(), trials = settle(p, lines, crosses, assist);
    assert.ok(trials >= 0, id + ": contradiction on a solvable board");
    for (const e of lines) assert.ok(answer.has(e), id + ": wrong line " + e);
    for (const e of crosses) assert.ok(!answer.has(e), id + ": wrong cross " + e);
    // 3. the same holds from every prefix of the answer (lines given in path order)
    const given = new Set();
    for (const e of [...answer].filter((_, k) => k % 3 === 0)) {
      given.add(e);
      const r = assist.deduce(p, given, new Set());
      assert.equal(r.contradiction, null, id + ": contradiction from correct lines");
      for (const x of r.lines) assert.ok(answer.has(x), id + ": wrong line from a partial position");
      for (const x of r.crosses) assert.ok(!answer.has(x), id + ": wrong cross from a partial position");
    }
    console.log(`${id}: ${p.w}x${p.h}, ${p.pairs} pairs, ${trials} assumptions, ${Math.round(100 * (1 - lines.size / total))}% left`);
    cases.push({ id, set: "sample", ...p, answer: paths });
  });
}
// the experiment scripts must never disagree with the answers
const dir = mkdtempSync(join(tmpdir(), "numlin-assist-")), file = join(dir, "cases.json");
writeFileSync(file, JSON.stringify(cases));
for (const args of [["deeper.mjs", file, "0", "1", "60"], ["either.mjs", file, "direct", "0", "1", "60"],
                    ["either.mjs", file, "trial", "0", "1", "60"], ["intuit.mjs", file, "0", "1", "60"]]) {
  const out = execFileSync(process.execPath, [join(here, args[0]), ...args.slice(1)], { encoding: "utf8" });
  let solved = 0, n = 0;
  for (const line of out.trim().split("\n")) {
    const r = JSON.parse(line);
    if (r.prec) continue;
    n++; solved += r.left === 0;
    // in intuit.mjs `wrong` counts guesses that were taken back, not disagreements
    if (args[0] !== "intuit.mjs") assert.equal(r.wrong, 0, args[0] + ": disagrees with the answer on " + r.id);
    assert.notEqual(r.state, "WRONG", args[0] + ": wrong conclusion on " + r.id);
  }
  console.log(`${args.slice(0, 1)}${args[0] === "either.mjs" ? " " + args[2] : ""}: ${solved}/${n} solved, no disagreement`);
}
