import test from 'node:test';
import assert from 'node:assert/strict';
import {Worker} from 'node:worker_threads';
import {Scheduler, defaults} from '../www/scheduler.js';

test('default layout races up to 400 cells immediately and leaves larger boards cube-only', () => {
  for (const [width, height, layout] of [[15, 15, 'C'], [20, 20, 'C'], [21, 21, 'A'], [25, 25, 'A'], [40, 10, 'C'], [20, 21, 'A']]) {
    for (const options of [undefined, {...defaults, threads: 2}]) {
      const workers = [];
      const s = new Scheduler({url: `https://puzz.link/p?numlin/${width}/${height}/1${'g'.repeat(width * height - 2)}1`, options,
        workerFactory: id => {workers.push(id); return {terminate() {}};}});
      assert.equal(s.o.layout, layout, `${width}x${height}`);
      assert.equal(s.o.plain_start, 'immediate');
      s.start();
      assert.equal(s.slots.length, s.o.threads);
      assert.equal(workers.length, s.o.threads + (layout === 'C' ? 1 : 0));
      assert.equal(workers.includes('plain'), layout === 'C');
      if (layout === 'C') assert.equal(workers[0], 'plain');
      s.stop();
    }
  }
});

test('explicit layout and portfolio options override the size rule', () => {
  for (const size of [15, 25]) for (const key of ['layout', 'portfolio']) for (const layout of ['A', 'B', 'C']) {
    const s = new Scheduler({url: `p?numlin/${size}/${size}/`, options: {...defaults, threads: 2, [key]: layout, plain_start: 'after_generation'},
      workerFactory: () => ({terminate() {}})});
    assert.equal(s.o.layout, layout);
    assert.equal(s.o.plain_start, 'after_generation');
    s.start();
    assert.equal(s.slots.length, s.o.threads - (layout === 'B' ? 1 : 0));
    assert.equal(s.plainSlot, undefined);
    s.stop();
  }
});

function mock(options = {}, failFactory) {
  const workers = []; let now = 0;
  const s = new Scheduler({url: 'p?numlin/2/2/1h1', options: {threads: 2, layout: 'C', plain_start: 'immediate', ...options}, now: () => now,
    workerFactory: id => {
      if (failFactory?.(id)) throw Error(`cannot create ${id}`);
      const w = {id, messages: [], postMessage(m) {this.messages.push(m);}, terminate() {this.terminated = true;},
        emit(data) {this.onmessage({data});}};
      workers.push(w); return w;
    }});
  s.start();
  const reply = (slot, data) => slot.worker.emit({type: slot.job.type, token: slot.job.token, ...data});
  const ready = slot => slot.worker.emit({type: 'ready'});
  const generation = (data = {}) => {ready(s.slots[0]); reply(s.slots[0], {cubes: [], extra_solutions: 1, gen_ms: 5, total_est: 0, ...data});};
  return {s, workers, ready, reply, generation, time: n => {now += n;}};
}
const answer = {width: 2, height: 2, links: [2, 8, 0, 0], has_empty: true};
test('layouts allocate N, N and N+1 workers; B with one thread runs plain only', () => {
  for (const [layout, cubes, total] of [['A', 2, 2], ['B', 1, 2], ['C', 2, 3]]) {
    const t = mock({layout}); assert.equal(t.s.slots.length, cubes); assert.equal(t.workers.length, total); t.s.stop();
  }
  const t = mock({layout: 'B', threads: 1});
  assert.equal(t.s.slots.length, 0); t.ready(t.s.plainSlot); t.reply(t.s.plainSlot, {answers: 0});
  assert.equal(t.s.result.winner, 'plain'); assert.equal(t.s.result.answers, 0);
});
test('plain starts before generation and uses the same options, max and empty cube', () => {
  const t = mock({full_cover: true, transform: 3}); const p = t.s.plainSlot; t.ready(p);
  const m = p.worker.messages[0];
  assert.equal(t.workers[0].id, 'plain'); assert.equal(m.type, 'solve');
  assert.deepEqual(m.cube, {edges: [], next: 0, est: 0}); assert.deepEqual(m.options, t.s.o); assert.equal(m.max, 2);
  t.time(123); t.reply(p, {answers: 1, answer});
  assert.equal(t.s.result.winner, 'plain'); assert.equal(t.s.result.answer, answer);
  assert.equal(t.s.result.plain_ms, 123); assert.equal(t.s.result.cube_ms, null);
  assert.ok(t.workers.every(w => w.terminated));
  const before = t.s.result; p.worker.emit({type: 'solve', token: m.token, answers: 2}); assert.equal(t.s.result, before);
});
test('cube winner cancels plain, preserves cube answer and records cube time', () => {
  const t = mock(); t.ready(t.s.plainSlot); const p = t.s.plainSlot.worker;
  t.time(50); t.generation({answer});
  assert.equal(t.s.result.winner, 'cubes'); assert.equal(t.s.result.answer, answer);
  assert.equal(t.s.result.cube_ms, 50); assert.equal(t.s.result.plain_ms, null);
  assert.ok(p.terminated); assert.equal(t.s.logs.filter(l => l === '[plain] cancelled').length, 1);
});
test('measurement keeps cubes after plain verdict and retains the winning diagram and wall time', () => {
  const t = mock({measure_cube: true}); t.ready(t.s.plainSlot);
  t.time(10); t.reply(t.s.plainSlot, {answers: 1, answer}); assert.equal(t.s.result, null);
  assert.equal(t.s.slots[0].worker.terminated, undefined);
  t.time(40); t.generation({answer: {...answer, links: []}});
  assert.equal(t.s.result.winner, 'plain'); assert.equal(t.s.result.wall_ms, 10);
  assert.equal(t.s.result.cube_ms, 50); assert.equal(t.s.result.answer, answer);
});
test('plain load, task and constructor failures leave cubes running', () => {
  for (const mode of ['load', 'task', 'constructor']) {
    const t = mock({}, id => mode === 'constructor' && id === 'plain');
    if (mode === 'load') t.s.plainSlot.worker.emit({type: 'error', error: 'load failure'});
    if (mode === 'task') {t.ready(t.s.plainSlot); t.reply(t.s.plainSlot, {error: 'task failure'});}
    assert.ok(t.s.active()); t.generation();
    assert.equal(t.s.result.status, 'complete'); assert.equal(t.s.result.winner, 'cubes'); assert.ok(t.s.result.plain_error);
  }
});
test('cube errors leave plain running; both errors terminate all workers', () => {
  for (const mode of ['load', 'task', 'constructor']) {
    const t = mock({}, id => mode === 'constructor' && id === 0);
    if (mode === 'load') t.s.slots[0].worker.onerror({message: 'load failure'});
    if (mode === 'task') {t.ready(t.s.slots[0]); t.reply(t.s.slots[0], {error: 'task failure'});}
    assert.ok(t.s.active()); t.ready(t.s.plainSlot); t.reply(t.s.plainSlot, {answers: 0});
    assert.equal(t.s.result.winner, 'plain'); assert.equal(t.s.result.answers, 0); assert.ok(t.s.result.cube_error);
    assert.ok(t.workers.every(w => w.terminated));
  }
  const t = mock(); t.s.slots[0].worker.emit({type: 'error', error: 'cubes failed'});
  t.s.plainSlot.worker.emit({type: 'error', error: 'plain failed'});
  assert.equal(t.s.result.status, 'error'); assert.match(t.s.result.error, /cubes failed.*plain failed/);
  assert.ok(t.workers.every(w => w.terminated));
});
test('Stop terminates both sides during loading and solving; stale tokens are ignored', () => {
  for (const solving of [false, true]) {
    const t = mock(); if (solving) t.ready(t.s.plainSlot);
    t.s.plainSlot.worker.emit({type: 'solve', token: -1, answers: 2}); assert.equal(t.s.result, null);
    t.s.stop(); assert.equal(t.s.result.status, 'stopped'); assert.equal(t.s.result.winner, null);
    assert.ok(t.workers.every(w => w.terminated)); assert.ok(t.s.logs.includes('[plain] cancelled'));
  }
});
test('delayed start waits for generation, and starts on cube failure too', () => {
  const t = mock({plain_start: 'after_generation'}); assert.equal(t.s.plainSlot, undefined);
  t.generation({cubes: [{edges: [], next: 0, est: 1}], extra_solutions: 0}); assert.ok(t.s.plainSlot); t.s.stop();
  const e = mock({plain_start: 'after_generation'}); e.s.slots[0].worker.emit({type: 'error', error: 'failed'});
  assert.ok(e.s.plainSlot); e.s.stop();
});

async function realRace(winner, options = {}, url = 'p?numlin/2/2/1h1') {
  const workers = []; let s, timer;
  const result = await new Promise((resolve, reject) => {
    s = new Scheduler({url, options: {threads: 2, layout: 'C', plain_start: 'immediate', ...options}, workerFactory: id => {
      const stall = winner === 'plain' ? (id === 'plain' ? null : 'cubes') : (id === 'plain' ? 'solve' : null);
      const thread = new Worker(new URL('./sat-worker.mjs', import.meta.url), {workerData: {stall}});
      const w = {postMessage: m => thread.postMessage(m), terminate() {this.terminated = true; return thread.terminate();}};
      thread.on('message', data => w.onmessage?.({data}));
      thread.on('error', e => w.onerror?.({message: e.message}));
      workers.push(w); return w;
    }, onChange(s) {if (s.result) resolve(s.result);}});
    timer = setTimeout(() => reject(Error('real wasm race timed out')), 30000);
    s.start();
  }).finally(() => {clearTimeout(timer); s?.stop(); for (const w of workers) w.terminate();});
  assert.equal(result.status, 'complete', result.error); assert.equal(result.winner, winner);
  assert.ok(workers.every(w => w.terminated)); return result;
}
test('worker_threads: actual plain wasm wins a small board and returns its diagram', async () => {
  const r = await realRace('plain'); assert.equal(r.answers, 1); assert.ok(r.answer?.links.length);
  assert.equal(r.answer_cube, 'plain');
});
test('worker_threads: actual cubes win while the plain worker stalls', async () => {
  const r = await realRace('cubes'); assert.equal(r.answers, 1); assert.ok(r.answer?.links.length);
});
test('worker_threads: both paths agree on zero, capped multiple, full-cover and short-only results', async () => {
  for (const [url, options, answers] of [
    ['p?numlin/2/2/1221', {}, 0], ['p?numlin/5/5/3i23l21o1g', {}, 2],
    ['p?numlin/2/2/1h1', {full_cover: true}, 0], ['p?numlin/2/2/1h1', {short_only: true}, 1],
  ]) {
    for (const winner of ['plain', 'cubes']) {
      const r = await realRace(winner, options, url); assert.equal(r.answers, answers, JSON.stringify({url, options, winner}));
      assert.equal(r.max_answers, options.short_only ? 1 : 2); assert.equal(!!r.answer, answers > 0);
    }
  }
});
