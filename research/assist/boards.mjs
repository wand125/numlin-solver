// Read framed-text boards (generator/samples/*.txt) and turn a finished edge set into paths.
import { readFileSync } from "node:fs";

export const key = (a, b) => a < b ? a + "-" + b : b + "-" + a;

/** Boards as `cli nl-gen` prints them: a "height width" line, then rows of tokens ("." or a number), blank line between boards. */
export function readBoards(file) {
  const out = [];
  for (const block of readFileSync(file, "utf8").split(/\n\s*\n/)) {
    const rows = block.trim().split("\n").map(r => r.trim().split(/\s+/));
    if (rows.length < 2) continue;
    const [h, w] = rows[0].map(Number), clues = rows.slice(1).flat().map(t => t === "." ? 0 : Number(t));
    if (rows.length !== h + 1 || clues.length !== w * h) throw new Error(file + ": bad board");
    out.push({ w, h, clues, pairs: new Set(clues.filter(Boolean)).size });
  }
  return out;
}

/** Direct rules and one-step assumptions to a fixed point. Returns the number of assumptions, or -1 on a contradiction. */
export function settle(p, lines, crosses, { deduce, assume }) {
  let trials = 0, r = deduce(p, lines, crosses);
  for (;;) {
    if (r.contradiction) return -1;
    for (const e of r.lines) lines.add(e);
    for (const e of r.crosses) crosses.add(e);
    const t = assume(r, Infinity, Infinity);
    if (t.contradiction) return -1;
    if (!t.step) return trials;
    trials++; (t.step.line ? lines : crosses).add(t.step.edge);
    r = deduce(p, lines, crosses);
  }
}

/** Every full-cover answer (up to `max`) by branching on an undecided edge after `settle`. Each answer is a set of edges. */
export function answers(p, assist, max = 2) {
  const found = [], total = p.w * p.h - p.pairs;
  (function search(lines, crosses) {
    if (found.length >= max || settle(p, lines, crosses, assist) < 0) return;
    if (lines.size === total) { if (pathsOf(p, lines)) found.push(lines); return; }
    for (let c = 0; c < p.w * p.h; c++) {
      for (const d of [c % p.w + 1 < p.w ? c + 1 : -1, c + p.w < p.w * p.h ? c + p.w : -1]) {
        const e = d < 0 ? null : key(c, d);
        if (!e || lines.has(e) || crosses.has(e)) continue;
        search(new Set([...lines, e]), new Set(crosses));
        search(new Set(lines), new Set([...crosses, e]));
        return;
      }
    }
  })(new Set(), new Set());
  return found;
}

/** Paths (lists of cells) of a full solution given as a set of "a-b" edges; null if the edges are not a valid answer. */
export function pathsOf(p, lines) {
  const n = p.w * p.h, adj = Array.from({ length: n }, () => []);
  for (const e of lines) { const [a, b] = e.split("-").map(Number); adj[a].push(b); adj[b].push(a); }
  const seen = new Uint8Array(n), paths = [];
  for (let s = 0; s < n; s++) {
    if (!p.clues[s] || seen[s]) continue;
    if (adj[s].length !== 1) return null;
    const path = [s]; seen[s] = 1;
    for (;;) {
      const next = adj[path[path.length - 1]].find(c => !seen[c]);
      if (next === undefined) break;
      if (p.clues[next] ? adj[next].length !== 1 : adj[next].length !== 2) return null;
      seen[next] = 1; path.push(next);
    }
    if (path.length < 2 || p.clues[path[path.length - 1]] !== p.clues[s]) return null;
    paths.push(path);
  }
  return paths.reduce((a, x) => a + x.length - 1, 0) === lines.size ? paths : null;   // no stray loop
}
