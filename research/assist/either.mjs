// 「いずれにしても」: マスごとに線の通り方を全部挙げ、各場合を進めて、どの場合でも共通に決まる線・×を確定する。
// mode=direct: 各場合を直接の手筋だけで進める / mode=trial: 各場合を手筋 + 一手仮定で進める
import { readFileSync } from "node:fs";
await import(new URL("./assist.js", import.meta.url));
const { deduce, assume } = globalThis.NumlinAssist;
const [, , file, mode = "direct", part = "0", parts = "1", budget = "300"] = process.argv;
const key = (a, b) => a < b ? a + "-" + b : b + "-" + a;
const cases = JSON.parse(readFileSync(file, "utf8")).filter((_, i) => i % +parts === +part);
function level1(p, lines, crosses, maxTrials = 1e9) {
  let trials = 0, r = deduce(p, lines, crosses);
  for (;;) {
    if (r.contradiction) return { ok: false, trials };
    for (const e of r.lines) lines.add(e);
    for (const e of r.crosses) crosses.add(e);
    if (trials >= maxTrials) return { ok: true, trials };
    const t = assume(r, 1e9, 1e9);
    if (t.contradiction) return { ok: false, trials };
    if (!t.step) return { ok: true, trials };
    trials++; (t.step.line ? lines : crosses).add(t.step.edge);
    r = deduce(p, lines, crosses);
  }
}
function branch(p, lines, crosses, on, off) {
  const l = new Set(lines), c = new Set(crosses);
  for (const e of on) l.add(e); for (const e of off) c.add(e);
  if (mode === "trial") return level1(p, l, c, 12).ok ? { l, c } : null;
  const r = deduce(p, l, c); if (r.contradiction) return null;
  for (const e of r.lines) l.add(e); for (const e of r.crosses) c.add(e);
  return { l, c };
}
const subsets = (a, k) => k === 0 ? [[]] : a.length < k ? [] : [...subsets(a.slice(1), k - 1).map(s => [a[0], ...s]), ...subsets(a.slice(1), k)];
for (const q of cases) {
  const p = { w: q.w, h: q.h, clues: q.clues, rule: q.rule }, W = q.w, N = q.w * q.h;
  const answer = new Set(); for (const path of q.answer) for (let i = 1; i < path.length; i++) answer.add(key(path[i - 1], path[i]));
  const lines = new Set(), crosses = new Set(), t0 = Date.now(), until = t0 + 1000 * +budget;
  const st = { id: q.id, set: q.set, n: q.w + "x" + q.h, mode, t1: 0, passes: 0, either: 0, eitherEdges: 0, elim: 0, elimEdges: 0, wrong: 0, timeout: false };
  let r1 = level1(p, lines, crosses); st.t1 += r1.trials; st.left1 = +(1 - lines.size / answer.size).toFixed(3);
  while (lines.size < answer.size && r1.ok) {
    if (Date.now() > until) { st.timeout = true; break; }
    st.passes++;
    const addL = new Set(), addC = new Set();
    for (let c = 0; c < N; c++) {
      if (Date.now() > until) { st.timeout = true; break; }
      const x = c % W, around = []; if (x > 0) around.push(c - 1); if (x < W - 1) around.push(c + 1); if (c >= W) around.push(c - W); if (c + W < N) around.push(c + W);
      const es = around.map(n => key(c, n)), und = es.filter(e => !lines.has(e) && !crosses.has(e));
      if (und.length < 2) continue;
      const need = (p.clues[c] ? 1 : 2) - es.filter(e => lines.has(e)).length;
      if (need < 0 || need > und.length) continue;
      const alive = [];
      const all = subsets(und, need);
      for (const on of all) { const b = branch(p, lines, crosses, on, und.filter(e => !on.includes(e))); if (b) alive.push(b); }
      if (!alive.length) { st.wrong++; continue; }
      let gl = [...alive[0].l].filter(e => !lines.has(e) && alive.every(b => b.l.has(e)));
      let gc = [...alive[0].c].filter(e => !crosses.has(e) && alive.every(b => b.c.has(e)));
      gl = gl.filter(e => !addL.has(e)); gc = gc.filter(e => !addC.has(e));
      if (!gl.length && !gc.length) continue;
      if (alive.length === 1) { st.elim++; st.elimEdges += gl.length + gc.length; } else { st.either++; st.eitherEdges += gl.length + gc.length; }
      for (const e of gl) addL.add(e); for (const e of gc) addC.add(e);
    }
    if (!addL.size && !addC.size) break;
    for (const e of addL) lines.add(e); for (const e of addC) crosses.add(e);
    r1 = level1(p, lines, crosses); st.t1 += r1.trials;
  }
  for (const e of lines) if (!answer.has(e)) st.wrong++; for (const e of crosses) if (answer.has(e)) st.wrong++;
  st.left = +(1 - lines.size / answer.size).toFixed(3); st.secs = +((Date.now() - t0) / 1000).toFixed(1);
  console.log(JSON.stringify(st));
}
