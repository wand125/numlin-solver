// 標準入力 [{key, w, h, clues, rule?, total}] → 標準出力 {key: {at, al, ad}}
import { readFileSync } from "node:fs";
import { availableParallelism } from "node:os";
import { Worker, isMainThread, parentPort, workerData } from "node:worker_threads";
import "./assist.js";

const { deduce, assume } = globalThis.NumlinAssist;

function measure(p) {
  if (p.unique === false || !Number.isInteger(p.total) || p.total <= 0 ||
      !Array.isArray(p.clues) || p.clues.length !== p.w * p.h) return;
  const lines = new Set(), crosses = new Set();
  let at = 0;
  let result = deduce(p, lines, crosses);
  const ad = result.lines.size / p.total;
  for (;;) {
    if (result.contradiction) return;
    for (const e of result.lines) lines.add(e);
    for (const e of result.crosses) crosses.add(e);
    if (lines.size > p.total) return;
    const { step, contradiction } = assume(result, Infinity, Infinity);
    if (contradiction) return;
    if (!step) return { at, al: 1 - lines.size / p.total, ad };
    (step.line ? lines : crosses).add(step.edge);
    at++;
    result = deduce(p, lines, crosses);
  }
}

function batch(items) {
  const results = Object.create(null);
  for (const p of items) {
    try {
      const value = measure(p);
      if (value) results[p.key] = value;
    } catch (error) {
      console.error("手筋の測定をスキップ", p.key, error.message);
    }
  }
  return results;
}

async function run(items) {
  // 初回は大きな盤を分散する。通常の追加分だけならワーカーを起動しない。
  const count = Math.min(6, Math.ceil(availableParallelism() / 2), Math.ceil(items.length / 32));
  if (count < 2) return batch(items);
  const groups = Array.from({ length: count }, () => []);
  [...items].sort((a, b) => b.w * b.h - a.w * a.h)
    .forEach((p, i) => groups[i % count].push(p));
  const parts = await Promise.all(groups.map(group => new Promise((resolve, reject) => {
    const worker = new Worker(new URL(import.meta.url), { workerData: group });
    worker.once("message", resolve);
    worker.once("error", reject);
  })));
  const result = Object.assign(Object.create(null), ...parts);
  return Object.fromEntries(items.map(p => [p.key, result[p.key]]));
}

if (isMainThread) {
  const items = JSON.parse(readFileSync(0, "utf8"));
  process.stdout.write(JSON.stringify(await run(items)) + "\n");
} else {
  parentPort.postMessage(batch(workerData));
}
