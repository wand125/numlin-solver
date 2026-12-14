import test from 'node:test';
import assert from 'node:assert/strict';
import {Worker} from 'node:worker_threads';
import {readFile} from 'node:fs/promises';
import {Scheduler} from '../www/scheduler.js';
import {CoopScheduler} from '../www/coop_scheduler.js';
import {PortfolioScheduler} from '../www/portfolio.js';
import createSolver from '../www/cspuz_solver_backend.js';

test('the single-threaded module retains all previous entry points', async () => {
  const m = await createSolver();
  assert.ok(m.HEAPU8.buffer instanceof ArrayBuffer);
  for (const name of ['solve_problem', 'enumerate_answers_problem', 'numlin_cubes', 'numlin_solve_cube',
    'numlin_split_cube', 'numlin_estimate_cube', 'numlin_coop']) {
    assert.equal(typeof m['_' + name], 'function', name);
  }
});

function fake(Driver = CoopScheduler, url = 'p?numlin/2/2/1h1', options = {}) {
  const workers = [], changes = [];
  const scheduler = new Driver({url, options: {threads: 3, ...options},
    workerFactory(id, kind) {
      const worker = {id, kind, tasks: [], postMessage(m) {this.tasks.push(m);},
        emit(data) {this.onmessage({data});}, terminate() {this.terminated = true;}};
      workers.push(worker); return worker;
    },
    onChange(s) {changes.push(s.phase);}});
  scheduler.start();
  return {scheduler, workers, changes};
}

test('stop closes all workers and discards late messages, errors and ticks', () => {
  const {scheduler: s, workers, changes} = fake();
  for (const w of workers) w.emit({type: 'ready'});
  s.stop();
  assert.equal(s.result.status, 'stopped');
  const count = changes.length;
  for (const w of workers) {
    assert.ok(w.terminated);
    w.emit({type: 'coop', token: w.tasks[0].token, packet: {hash: 'deadbeef'}});
    w.onerror({message: 'late error'});
    assert.equal(w.tasks.length, 1);
  }
  s.tick(); s.stop();
  assert.equal(changes.length, count);
  assert.equal(changes.filter(x => x === 'stopped').length, 1);
});

test('worker and protocol errors fail the whole team, including startup failures', () => {
  for (const event of ['onerror', 'onmessageerror', 'load', 'reply']) {
    const {scheduler: s, workers} = fake();
    const w = workers[1];
    if (event === 'load') w.emit({type: 'error', error: 'failed to load'});
    else if (event === 'reply') {
      w.emit({type: 'ready'});
      w.emit({type: 'coop', token: w.tasks[0].token, packet: {}});
    } else w[event]({message: 'failed'});
    assert.equal(s.result.status, 'error');
    assert.ok(s.result.error);
    assert.ok(workers.every(w => w.terminated));
  }
  let closed = false;
  const s = new CoopScheduler({url: '', options: {threads: 2}, workerFactory(id) {
    if (id) throw Error('cannot spawn');
    return {terminate() {closed = true;}};
  }});
  s.start();
  assert.equal(s.result.error, 'cannot spawn');
  assert.ok(closed);
});

test('only the coordinator starts after all encoding fingerprints arrive', () => {
  const {scheduler: s, workers} = fake();
  for (const w of [...workers].reverse()) {
    w.emit({type: 'ready'});
    const {token, payload} = w.tasks[0];
    assert.equal(payload.op, 'init');
    assert.equal(payload.interval, w.id === 0 ? 128 : 512);
    w.emit({type: 'coop', token: token + 100, packet: {hash: 'stale'}});
    w.emit({type: 'coop', token, packet: {hash: 'same'}});
  }
  assert.deepEqual(workers.map(w => w.tasks.length), [2, 1, 1]);
  const {token, payload} = workers[0].tasks[1];
  assert.deepEqual(payload, {op: 'start', hashes: ['same', 'same', 'same']});
  workers[0].emit({type: 'coop', token, packet: {finished: true, answers: 1, done: 0,
    shared: 0, conflicts: 0, initial: 1, total: 1, jobs: []}});
  assert.equal(s.phase, 'error');
  assert.match(s.result.error, /partition/);
});

test('400 cells waits 500 ms, cancels its pending timer, and fails fast after SAT starts', t => {
  t.mock.timers.enable({apis: ['setTimeout']});
  for (const cells of [400, 420]) {
    const url = `p?numlin/20/${cells/20}/1${'g'.repeat(cells - 2)}1`;
    const {scheduler: s, workers, changes} = fake(PortfolioScheduler, url);
    if (cells === 400) {
      t.mock.timers.tick(499);
      assert.deepEqual(workers.map(w => w.kind), ['dfs']);
      t.mock.timers.tick(1);
    }
    assert.deepEqual(workers.map(w => w.kind), ['dfs', 'sat', 'sat']);
    workers[2].onerror({message: 'worker failed'});
    assert.equal(s.result.status, 'error');
    assert.ok(workers.every(w => w.terminated));
    const count = changes.length;
    workers[0].emit({type: 'ready'});
    assert.equal(changes.length, count);
  }
  const early = fake(PortfolioScheduler);
  early.scheduler.stop();
  t.mock.timers.tick(500);
  assert.equal(early.workers.length, 1);
  assert.equal(early.scheduler.result.status, 'stopped');
});

test('one portfolio worker hands off DFS to SAT without overlap', t => {
  t.mock.timers.enable({apis: ['setTimeout']});
  const {scheduler: s, workers} = fake(PortfolioScheduler, undefined, {threads: 1});
  t.mock.timers.tick(500);
  assert.ok(workers[0].terminated);
  assert.equal(s.workers(), 1);
  assert.equal(workers[1].kind, 'sat');
  s.stop();
  assert.ok(workers.every(w => w.terminated));
});

async function solve(url, options = {}, Driver = CoopScheduler) {
  const workers = [], reports = [];
  let s, timer;
  try {
    const r = await new Promise((resolve, reject) => {
      s = new Driver({url, options: {threads: 3, ...options},
        workerFactory() {
          const thread = new Worker(new URL('./sat-worker.mjs', import.meta.url));
          const w = {postMessage: msg => thread.postMessage(msg),
            terminate() { this.terminated = true; return thread.terminate(); }};
          thread.on('message', data => w.onmessage({data}));
          thread.on('error', e => w.onerror(e));
          workers.push(w);
          return w;
        },
        onChange(s) {
          if (s.result) resolve(s.result);
          else reports.push([s.done, s.liveTotal(), s.workDone(), s.elapsed(), s.cpu]);
        }});
      timer = setTimeout(() => reject(Error('cooperative worker timeout')), 45000);
      s.start();
    });
    assert.ok(workers.every(w => w.terminated));
    assert.ok(reports.length && reports.flat().every(Number.isFinite));
    assert.doesNotMatch(s.logs.join(' '), /undefined|NaN/);
    return r;
  } finally {
    clearTimeout(timer); s?.stop();
    await Promise.all(workers.map(w => w.terminate()));
  }
}

test('real wasm agrees with unrestricted flow SAT on zero, one and two answers', async () => {
  for (const [url, count] of [
    ['p?numlin/2/2/1221', 0], ['p?numlin/2/2/1h1', 1], ['p?numlin/1/3/1g1', 1],
    ['p?numlin/6/3/g1h33122g44j55', 2],
  ]) {
    const single = await solve(url, {threads: 1, layout: 'B', flow: 'on', rules: 'off'}, Scheduler);
    assert.equal(single.status, 'complete', single.error);
    assert.equal(single.answers, count);
    for (const threads of [1, 3]) {
      const r = await solve(url, {threads, check: true});
      assert.equal(r.status, 'complete', r.error);
      assert.equal(r.answers, count);
      assert.equal(r.winner, 'coop');
      assert.equal(r.worker_count, threads);
      if (count < 2) {
        assert.deepEqual(r.answer, single.answer);
        assert.equal(r.solved, r.cubes);
      } else {
        // Either path around the middle pair can arrive first.
        assert.deepEqual(r.answer.links, r.answer.links[0] === 6
          ? [6,8,0,0,2,8, 1,2,8,0,2,8, 0,0,0,0,2,8]
          : [0,2,10,12,2,8, 4,2,8,5,2,8, 3,10,10,9,2,8]);
      }
    }
  }
});

test('real wasm exchanges clauses, donates and exhausts all leaves', {timeout: 60000}, async () => {
  const boards = await readFile(new URL('./boards.txt', import.meta.url), 'utf8');
  const url = boards.split('\n').find(row => row.startsWith('o15c ')).split(' ')[1];
  const r = await solve(url, {cubes: 1, interval: 8, split_warmup: 0, split_after: 1, check: true});
  const single = await solve(url, {threads: 1, layout: 'B', flow: 'on', rules: 'off'}, Scheduler);
  assert.equal(r.status, 'complete', r.error);
  assert.equal(r.answers, 1);
  assert.deepEqual(r.answer, single.answer);
  assert.ok(r.steals > 0);
  assert.equal(r.solved, r.cubes);
  assert.equal(r.cubes, r.steals + 1);
  assert.ok(r.shared > 0 && r.imports > 0, JSON.stringify([r.shared, r.imports]));
});

test('real wasm returns an error for malformed input', async () => {
  const r = await solve('p?numlin/2/2/1');
  assert.equal(r.status, 'error');
  assert.ok(r.error);
});
