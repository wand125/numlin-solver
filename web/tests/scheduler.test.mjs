import test from 'node:test';
import assert from 'node:assert/strict';
import {Scheduler, defaults, fingerprint} from '../www/scheduler.js';
const cube = (id, est = 10) => ({id, edges:[[0,1,false]], next:2, est});
function setup(threads = 2, options = {}) {
  const workers = []; let now = 0;
  const scheduler = new Scheduler({url:'p?numlin/2/2/1h1', options:{layout:'A', threads, max:10, steal_min:0, ...options}, now:()=>now,
    workerFactory:id => {
      const w = {id, messages:[], terminated:false, postMessage(m) { this.messages.push(m); }, terminate() { this.terminated=true; }, emit(data) { this.onmessage({data}); }};
      workers.push(w); return w;
    }});
  scheduler.start();
  const reply = (id, data) => {
    const slot = scheduler.slots[id]; const job = slot.job;
    slot.worker.emit({type:job.type, token:job.token, memory_bytes:268435456, ...data});
  };
  const ready = id => scheduler.slots[id].worker.emit({type:'ready', memory_bytes:268435456});
  for (let id=0; id<threads; id++) ready(id);
  const generate = (cubes, extra_solutions=0) => reply(0, {cubes, extra_solutions, gen_ms:3, total_est:cubes.reduce((s,c)=>s+c.est,0)});
  return {s:scheduler, workers, reply, ready, generate, time:ms=>{now+=ms;}};
}
test('roots are scheduled heaviest first and answer counts include generation extras', () => {
  const t=setup(2,{steal:false}); t.generate([cube(0,2),cube(1,9),cube(2,4)],1);
  assert.equal(t.s.nodes[t.s.slots[0].job.id].cube.est,9);
  t.reply(0,{answers:0,elapsed_ms:10}); t.reply(1,{answers:1,elapsed_ms:20}); t.reply(0,{answers:0,elapsed_ms:30});
  assert.equal(t.s.result.answers,2); assert.equal(t.s.result.cpu_ms,60);
  assert.equal(t.s.result.status,'complete'); assert.ok(t.workers.every(w=>w.terminated));
});
test('split extras alone can finish before any SAT cube starts', () => {
  const t=setup(2,{max:2}); t.generate([],2);
  assert.equal(t.s.result.answers,2); assert.equal(t.s.result.solved,0);
});
test('original wins after one child, discarding resolved and queued descendants', () => {
  const t=setup(); t.generate([cube(0)]);
  assert.equal(t.s.slots[1].job.type,'split');
  t.reply(1,{cubes:[cube(0,6),cube(1,4)],extra_solutions:0});
  t.reply(1,{answers:1,elapsed_ms:10});
  const staleWorker=t.s.slots[1].worker; const staleJob=t.s.slots[1].job;
  t.reply(0,{answers:1,elapsed_ms:20});
  assert.equal(t.s.result.answers,1); assert.ok(staleWorker.terminated);
  staleWorker.emit({type:'solve',token:staleJob.token,answers:9,elapsed_ms:30});
  assert.equal(t.s.result.answers,1);
});
test('children win, include split extras once and terminate the original', () => {
  const t=setup(); t.generate([cube(0)]); const original=t.s.slots[0].worker;
  t.reply(1,{cubes:[cube(0,6),cube(1,4)],extra_solutions:1});
  t.time(500); t.reply(1,{answers:0,elapsed_ms:10});
  t.time(500); t.reply(1,{answers:1,elapsed_ms:20});
  assert.equal(t.s.result.answers,2); assert.ok(original.terminated);
  assert.equal(t.s.result.interrupted_ms,1000); assert.equal(t.s.result.cpu_ms,1030);
});
test('original finishes during splitting; stale split cannot create new work', () => {
  const t=setup(); t.generate([cube(0)]);
  const splitting=t.s.slots[1].worker; const token=t.s.slots[1].job.token;
  t.reply(0,{answers:1,elapsed_ms:20});
  splitting.emit({type:'split',token,cubes:[cube(0),cube(1)],extra_solutions:1});
  assert.equal(t.s.nodes.length,1); assert.equal(t.s.result.answers,1);
});
test('an exhausted split settles and interrupts its original', () => {
  const t=setup(); t.generate([cube(0)]);
  t.reply(1,{cubes:[],extra_solutions:1});
  assert.equal(t.s.result.answers,1); assert.equal(t.s.result.solved,0);
});
test('partial descendants reaching the cap stop all workers', () => {
  const t=setup(2,{max:2}); t.generate([cube(0)]);
  t.reply(1,{cubes:[cube(0),cube(1)],extra_solutions:0});
  t.reply(1,{answers:2,elapsed_ms:1});
  assert.equal(t.s.result.answers,2); assert.equal(t.s.nodes[0].resolved,false);
  assert.ok(t.workers.every(w=>w.terminated));
});
test('idle ticks wait for steal-min and do not split a victim twice', () => {
  const t=setup(2,{steal_min:20}); t.generate([cube(0)]);
  assert.equal(t.s.slots[1].job,null); t.time(19999); t.s.tick(); assert.equal(t.s.slots[1].job,null);
  t.time(1); t.s.tick(); assert.equal(t.s.slots[1].job.type,'split');
  t.reply(1,{cubes:[cube(0)],extra_solutions:0,unsplittable:true});
  t.s.tick(); assert.equal(t.s.slots[1].job,null); t.reply(0,{answers:1,elapsed_ms:10});
  assert.equal(t.s.result.steals,1);
});
test('stop and errors leave an incomplete result and terminate workers', () => {
  const t=setup(); t.generate([cube(0)]); t.s.stop();
  assert.equal(t.s.result.status,'stopped'); assert.ok(t.workers.every(w=>w.terminated));
  const e=setup(); e.reply(0,{error:'bad URL'}); assert.equal(e.s.result.status,'error'); assert.equal(e.s.result.error,'bad URL');
});
test('short-only normalizes max to one; fingerprints match native FNV arithmetic', () => {
  const t=setup(1,{short_only:true}); assert.equal(t.s.o.max,1);
  assert.equal(fingerprint([]),'cbf29ce484222325'); assert.equal(defaults.probes,100);
});
test('nested steals propagate a settled subtree and cancel both ancestor originals', () => {
  const t=setup(4);t.generate([cube(0)]);const root=t.s.slots[0].worker;
  t.reply(1,{cubes:[cube(0,6),cube(1,4)],extra_solutions:0});
  assert.equal(t.s.slots[3].job.type,'split');
  const childOriginal=t.s.slots[1].worker;
  t.reply(2,{answers:1,elapsed_ms:1});
  t.reply(3,{cubes:[cube(0,3),cube(1,3)],extra_solutions:0});
  t.reply(2,{answers:0,elapsed_ms:1});
  t.reply(3,{answers:1,elapsed_ms:1});
  assert.equal(t.s.result.answers,2);assert.ok(root.terminated);assert.ok(childOriginal.terminated);
  assert.equal(t.s.nodes[0].answers,2);assert.equal(t.s.result.steals,2);
});

test('first answer survives later cube answers, cancellation and answer caps', () => {
  const t=setup(2,{max:2,steal:false});t.generate([cube(0),cube(1)]);
  const first={width:2,height:2,links:[2,12,0,1],has_empty:true};
  const later={...first,links:[4,0,3,8]};
  t.reply(1,{answers:1,answer:first,elapsed_ms:10});
  assert.equal(t.s.answer,first);
  t.reply(0,{answers:1,answer:later,elapsed_ms:20});
  assert.equal(t.s.result.answers,2);assert.equal(t.s.result.answer,first);
  assert.equal(t.s.result.answer_cube,1);
  assert.equal(t.s.logs.filter(s=>s.startsWith('[answer]')).length,1);
});

test('an exhausted generation also carries an answer without counting it twice', () => {
  const t=setup(1,{max:2});
  const answer={width:2,height:2,links:[2,8,0,0],has_empty:true};
  t.reply(0,{cubes:[],extra_solutions:1,answer,gen_ms:1,total_est:0});
  assert.equal(t.s.result.answer,answer);assert.equal(t.s.result.answers,1);
  assert.equal(t.s.result.answer_cube,'generation');
});
