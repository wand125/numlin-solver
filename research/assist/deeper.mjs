// 解け残る盤が、補助 + 場合分けでどこまで解けるかを測る。
// 段 1: 直接の手筋 + 一手仮定（補助そのもの）
// 段 2: 場合分け（未定の辺を「線」「×」の両方で直接の手筋まで進め、共通して決まるものを確定。片方が矛盾なら他方）
// 段 3: 二段の仮定（未定の辺を仮定したうえで段 1 を回し、矛盾すれば逆を確定。両方通れば共通部分を確定）
import { readFileSync } from "node:fs";
await import(new URL("./assist.js", import.meta.url));
const { deduce, assume } = globalThis.NumlinAssist;
const [, , file, part = "0", parts = "1", budget = "180"] = process.argv;
const key = (a, b) => a < b ? a + "-" + b : b + "-" + a;
const cases = JSON.parse(readFileSync(file, "utf8")).filter((_, i) => i % +parts === +part);
function allEdges(p) {
  const out = [];
  for (let c = 0; c < p.w * p.h; c++) { if (c % p.w < p.w - 1) out.push(key(c, c + 1)); if (c + p.w < p.w * p.h) out.push(key(c, c + p.w)); }
  return out;
}
// 段 1 を不動点まで。{ok:false} は矛盾。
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
    trials++;
    (t.step.line ? lines : crosses).add(t.step.edge);
    r = deduce(p, lines, crosses);
  }
}
function degreeLeft(p, lines) {       // 線の端（数字マス、線が 1 本だけのマス）
  const d = new Int8Array(p.w * p.h);
  for (const e of lines) { const [a, b] = e.split("-").map(Number); d[a]++; d[b]++; }
  return c => p.clues[c] ? d[c] === 0 : d[c] === 1;
}
for (const q of cases) {
  const p = { w: q.w, h: q.h, clues: q.clues, rule: q.rule };
  const answer = new Set(); for (const path of q.answer) for (let i = 1; i < path.length; i++) answer.add(key(path[i - 1], path[i]));
  const edges = allEdges(p), t0 = Date.now(), until = t0 + 1000 * +budget;
  const lines = new Set(), crosses = new Set();
  const stat = { id: q.id, set: q.set, n: q.w + "x" + q.h, pairs: q.pairs, conf: q.conf, t1: 0, split: 0, deep: 0, wrong: 0 };
  const sound = () => { for (const e of lines) if (!answer.has(e)) stat.wrong++; for (const e of crosses) if (answer.has(e)) stat.wrong++; };
  let r1 = level1(p, lines, crosses); stat.t1 += r1.trials; stat.left1 = +(1 - lines.size / answer.size).toFixed(3);
  let timeout = false;
  outer: while (lines.size < answer.size && r1.ok) {
    const und = edges.filter(e => !lines.has(e) && !crosses.has(e));
    const end = degreeLeft(p, lines);
    und.sort((x, y) => { const f = e => { const [a, b] = e.split("-").map(Number); return (end(a) ? 0 : 1) + (end(b) ? 0 : 1); }; return f(x) - f(y); });
    // 段 2: 場合分け（直接の手筋だけ）
    let progressed = false;
    for (const e of und) {
      if (Date.now() > until) { timeout = true; break outer; }
      const a = deduce(p, new Set([...lines, e]), crosses), b = deduce(p, lines, new Set([...crosses, e]));
      const add = [];
      if (a.contradiction && b.contradiction) { stat.wrong++; break outer; }
      if (a.contradiction) add.push([e, false]); else if (b.contradiction) add.push([e, true]);
      else {
        for (const x of a.lines) if (b.lines.has(x) && !lines.has(x)) add.push([x, true]);
        for (const x of a.crosses) if (b.crosses.has(x) && !crosses.has(x)) add.push([x, false]);
      }
      if (add.length) { for (const [x, ln] of add) (ln ? lines : crosses).add(x); stat.split++; progressed = true; break; }
    }
    if (!progressed) {
      // 段 3: 二段の仮定（線の端に接する辺から）
      for (const e of und) {
        if (Date.now() > until) { timeout = true; break outer; }
        const la = new Set([...lines, e]), ca = new Set(crosses), lb = new Set(lines), cb = new Set([...crosses, e]);
        const a = level1(p, la, ca, 12), b = a.ok ? level1(p, lb, cb, 12) : { ok: true };
        const add = [];
        if (!a.ok) add.push([e, false]);
        else if (!b.ok) add.push([e, true]);
        else {
          for (const x of la) if (lb.has(x) && !lines.has(x)) add.push([x, true]);
          for (const x of ca) if (cb.has(x) && !crosses.has(x)) add.push([x, false]);
        }
        if (add.length) { for (const [x, ln] of add) (ln ? lines : crosses).add(x); stat.deep++; progressed = true; break; }
      }
    }
    if (!progressed) break;
    r1 = level1(p, lines, crosses); stat.t1 += r1.trials;
  }
  sound();
  stat.left = +(1 - lines.size / answer.size).toFixed(3); stat.secs = +((Date.now() - t0) / 1000).toFixed(1); stat.timeout = timeout;
  console.log(JSON.stringify(stat));
}
