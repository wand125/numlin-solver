// 「直感でつなぐ」を測る。補助（手筋 + 一手仮定）で止まった局面で、直感の一手がどれだけ当たるか、
// 直感の一手 → 補助 → 行き詰まったら戻す、でどこまで解けるか。
import { readFileSync } from "node:fs";
await import(new URL("./assist.js", import.meta.url));
const { deduce, assume } = globalThis.NumlinAssist;
const [, , file, part = "0", parts = "1", budget = "60"] = process.argv;
const key = (a, b) => a < b ? a + "-" + b : b + "-" + a;
const cases = JSON.parse(readFileSync(file, "utf8")).filter((_, i) => i % +parts === +part);
function level1(p, lines, crosses) {
  let trials = 0, r = deduce(p, lines, crosses);
  for (;;) {
    if (r.contradiction) return { ok: false, trials };
    for (const e of r.lines) lines.add(e);
    for (const e of r.crosses) crosses.add(e);
    const t = assume(r, 1e9, 1e9);
    if (t.contradiction) return { ok: false, trials };
    if (!t.step) return { ok: true, trials };
    trials++; (t.step.line ? lines : crosses).add(t.step.edge);
    r = deduce(p, lines, crosses);
  }
}
// 局面から直感の候補を作る。[{rule, edge, score}]
function proposals(p, lines, crosses) {
  const W = p.w, H = p.h, N = W * H, deg = new Int8Array(N), nb = Array.from({ length: N }, () => []);
  for (const e of lines) { const [a, b] = e.split("-").map(Number); deg[a]++; deg[b]++; nb[a].push(b); nb[b].push(a); }
  const comp = new Int32Array(N).fill(-1), label = [], ends = [];
  for (let s = 0; s < N; s++) {
    if (comp[s] >= 0 || (!deg[s] && !p.clues[s])) continue;
    const id = label.length, st = [s]; comp[s] = id; let lab = 0, nclue = 0; const open = [];
    while (st.length) { const c = st.pop(); if (p.clues[c]) { lab = p.clues[c]; nclue++; if (deg[c] === 0) open.push(c); } else if (deg[c] === 1) open.push(c); for (const d of nb[c]) if (comp[d] < 0) { comp[d] = id; st.push(d); } }
    label.push(nclue === 1 ? lab : 0); ends.push(open);
  }
  const around = c => { const o = [], x = c % W; if (x > 0) o.push(c - 1); if (x < W - 1) o.push(c + 1); if (c >= W) o.push(c - W); if (c + W < N) o.push(c + W); return o; };
  const free = (a, b) => !lines.has(key(a, b)) && !crosses.has(key(a, b));
  const byLabel = new Map();
  label.forEach((l, i) => { if (l && ends[i].length === 1) { if (!byLabel.has(l)) byLabel.set(l, []); byLabel.get(l).push(ends[i][0]); } });
  const out = [];
  for (const [, es] of byLabel) {
    if (es.length !== 2) continue;
    for (const [e, goal] of [[es[0], es[1]], [es[1], es[0]]]) {
      const cand = around(e).filter(n => free(e, n) && (n === goal || (deg[n] === 0 && !p.clues[n])));
      if (cand.length < 2) continue;
      // 相手の端までの距離（空いているマスだけを通る）
      const dist = new Int32Array(N).fill(-1); dist[goal] = 0; const q = [goal];
      for (let i = 0; i < q.length; i++) { const c = q[i]; for (const n of around(c)) if (dist[n] < 0 && free(c, n) && (deg[n] === 0 && !p.clues[n])) { dist[n] = dist[c] + 1; q.push(n); } }
      const ds = cand.map(n => dist[n] < 0 ? 1e9 : dist[n]), best = Math.min(...ds);
      const toward = ds.filter(d => d === best).length === 1 && best < 1e9 ? cand[ds.indexOf(best)] : -1;
      const straight = deg[e] === 1 ? cand.find(n => n - e === e - nb[e][0]) ?? -1 : -1;
      const ex = e % W, ey = (e / W) | 0, gx = goal % W, gy = (goal / W) | 0, man = Math.abs(ex - gx) + Math.abs(ey - gy);
      // 同じ行・列で、あいだが全部空いている（まっすぐつなげる）
      let lineTo = -1;
      if ((ex === gx || ey === gy) && best + 1 === man && toward >= 0) lineTo = toward;
      if (lineTo >= 0) out.push({ rule: "まっすぐ届く", edge: key(e, lineTo), score: 100 - man });
      if (toward >= 0 && toward === straight) out.push({ rule: "直進で近づく", edge: key(e, toward), score: 60 - best });
      else if (toward >= 0 && best + 1 <= 6) out.push({ rule: "近い相手へ", edge: key(e, toward), score: 40 - best });
      else if (toward >= 0) out.push({ rule: "相手へ近づく", edge: key(e, toward), score: 20 - Math.min(19, best / 4) });
      if (straight >= 0 && straight !== toward) out.push({ rule: "直進", edge: key(e, straight), score: 5 });
    }
  }
  return out.sort((a, b) => b.score - a.score);
}
const prec = {};
for (const q of cases) {
  const p = { w: q.w, h: q.h, clues: q.clues, rule: q.rule };
  const answer = new Set(); for (const path of q.answer) for (let i = 1; i < path.length; i++) answer.add(key(path[i - 1], path[i]));
  let lines = new Set(), crosses = new Set();
  level1(p, lines, crosses);
  // 当たり率（止まった最初の局面で）
  const seen = new Set();
  for (const pr of proposals(p, lines, crosses)) {
    if (seen.has(pr.rule + pr.edge)) continue; seen.add(pr.rule + pr.edge);
    const k = (q.set ?? "all") + "|" + pr.rule; prec[k] ??= [0, 0]; prec[k][0]++; prec[k][1] += answer.has(pr.edge);
  }
  // 直感の一手 → 補助 → 行き詰まったら戻して×（深さ優先）
  const t0 = Date.now(), stack = []; let guesses = 0, wrong = 0, state = "stuck";
  for (;;) {
    if (lines.size === answer.size) { state = [...lines].every(e => answer.has(e)) ? "solved" : "WRONG"; break; }
    if (Date.now() - t0 > 1000 * +budget) { state = "timeout"; break; }
    const pr = proposals(p, lines, crosses).find(x => !lines.has(x.edge) && !crosses.has(x.edge));
    if (!pr) { state = "no-idea"; break; }
    guesses++;
    stack.push({ lines: new Set(lines), crosses: new Set(crosses), edge: pr.edge, right: answer.has(pr.edge) });
    lines.add(pr.edge);
    let ok = level1(p, lines, crosses).ok;
    while (!ok) {                                   // 行き詰まり: 最後の直感を取り消して×にする
      const g = stack.pop();
      if (!g) { state = "WRONG"; break; }
      wrong++; lines = g.lines; crosses = g.crosses; crosses.add(g.edge);
      ok = level1(p, lines, crosses).ok;
    }
    if (state === "WRONG") break;
  }
  console.log(JSON.stringify({ id: q.id, set: q.set, n: q.w + "x" + q.h, state, guesses, wrong, pending_wrong: stack.filter(g => !g.right).length, left: +(1 - lines.size / answer.size).toFixed(3), secs: +((Date.now() - t0) / 1000).toFixed(1) }));
}
console.log(JSON.stringify({ prec }));
