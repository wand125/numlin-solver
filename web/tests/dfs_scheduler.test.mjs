import test from 'node:test';
import assert from 'node:assert/strict';
import {Worker} from 'node:worker_threads';
import {readFile} from 'node:fs/promises';
import {DFSScheduler, directionQueue} from '../www/dfs_scheduler.js';

function setup(direction='all', threads=3, options={}) {
  const workers = []; let now=0;
  const s = new DFSScheduler({url:'p?numlin/2/2/1h1', options:{direction,threads,...options}, now:()=>now,
    workerFactory:()=> {
      const worker = {messages:[], postMessage(m) {this.messages.push(m);}, terminate() {this.terminated=true;}, emit(data) {this.onmessage({data});}};
      workers.push(worker); return worker;
    }});
  s.start();
  const ready = id => workers[id].emit({type:'ready',memory_bytes:268435456});
  const reply = (id,data) => workers[id].emit({...s.slots[id].job, ...data});
  return {s, workers, ready, reply, time:ms=>{now+=ms;}};
}

test('recommended-first queue contains each direction once; fixed and recommended use one worker', () => {
  assert.deepEqual(directionQueue('all',6), [6,0,1,2,3,4,5,7]);
  assert.deepEqual(directionQueue('recommended',6), [6]);
  assert.deepEqual(directionQueue('2',6), [2]);
  for (const bad of ['8','', '1.5','oops']) assert.throws(()=>directionQueue(bad,6));
  for (const direction of ['recommended','2','-1']) {
    const t=setup(direction,8); assert.equal(t.workers.length,1);
    t.ready(0); t.reply(0,{recommended:6});
    assert.equal(t.s.slots[0].job.direction,direction==='2'?2:6); t.s.stop();
  }
});

test('bounded workers dequeue distinct directions and first finish terminates all, including late replies', () => {
  const t=setup(); t.ready(1);t.ready(2);t.ready(0);t.reply(0,{recommended:6});
  assert.deepEqual(t.s.slots.map(s=>s.job.direction),[6,0,1]);
  assert.deepEqual(t.s.queue,[2,3,4,5,7]);
  const stale={...t.s.slots[0].job};
  t.time(100);t.reply(2,{direction:1,recommended:6,solutions:1,steps:123,elapsed_ms:80,first_has_empty:false});
  assert.equal(t.s.result.direction,1);assert.equal(t.s.result.solutions,1);
  assert.equal(t.s.startedDirections,3);assert.equal(t.s.done,1);
  assert.equal(t.s.cpu,280);assert.ok(t.workers.every(w=>w.terminated));
  t.workers[0].emit({...stale,direction:6,solutions:99});
  assert.equal(t.s.result.solutions,1);
  assert.equal(t.s.recent[0].id,'dir 1');
});

test('late-ready workers take the next queued direction; at most eight workers', () => {
  const t=setup('all',64);assert.equal(t.workers.length,8);
  t.ready(0);t.reply(0,{recommended:6});
  for(let id=7;id>0;id--) t.ready(id);
  assert.deepEqual(t.workers.flatMap(w=>w.messages.filter(m=>m.type==='dfs').map(m=>m.options.direction)).sort(),[0,1,2,3,4,5,6,7]);
  assert.equal(t.s.queue.length,0);t.s.stop();
});

test('zero solutions also wins; stop, load errors, task errors and stale tokens are handled', () => {
  const t=setup('all',1);t.ready(0);t.reply(0,{recommended:6});
  t.workers[0].emit({type:'dfs',token:-1,error:'stale'});assert.equal(t.s.phase,'solving');
  t.reply(0,{direction:6,solutions:0,steps:1,elapsed_ms:2,first_has_empty:null});
  assert.equal(t.s.result.status,'complete');assert.equal(t.s.result.answers,0);assert.equal(t.s.startedDirections,1);
  const stopped=setup();stopped.s.stop();assert.equal(stopped.s.result.status,'stopped');
  const load=setup();load.workers[0].emit({type:'error',error:'cannot load'});
  assert.equal(load.s.result.error,'cannot load');assert.ok(load.workers.every(w=>w.terminated));
  const bad=setup();bad.ready(0);bad.reply(0,{error:'invalid URL'});assert.equal(bad.s.result.error,'invalid URL');
});

test('first-finish DFS result includes the winning direction answer', () => {
  const t=setup();t.ready(0);t.reply(0,{recommended:6});t.ready(1);
  const answer={width:2,height:2,links:[2,8,0,0],has_empty:true};
  t.reply(1,{direction:0,solutions:1,steps:3,elapsed_ms:5,first_has_empty:true,answer});
  assert.equal(t.s.result.answer,answer);
  assert.equal(t.s.result.direction,0);
});

function continuation(options={}, raceBudget=320000) {
  const t=setup('race',8,options);
  assert.equal(t.s.progress(),null); assert.equal(t.s.estTotal(),null);
  t.workers.forEach((_,id)=>t.ready(id)); t.reply(0,{recommended:6});
  for (let id=0;id<8;id++) t.reply(id,{direction:t.s.slots[id].raceDirection,
    steps:raceBudget,progress:0.1,est_total:raceBudget*10,finished:false,
    race_budget:raceBudget,solutions:0,elapsed_ms:10});
  assert.equal(t.s.continuation.direction,6);
  assert.equal(t.s.progress(),null); assert.equal(t.s.estTotal(),null);
  return t;
}

test('race continuation adapts slice budgets, reports progress and throttles logs', () => {
  const t=continuation();
  const slice=(wall,extra={})=>{
    t.time(wall);
    t.reply(0,{direction:6,steps:1000000,progress:0.2,est_total:5000000,
      elapsed_ms:t.s.now(),finished:false,solutions:0,...extra});
  };
  const budget=()=>t.workers[0].messages.at(-1).budget;
  assert.equal(budget(),320000);
  slice(249); assert.equal(budget(),640000);
  assert.equal(t.s.progress(),0.2); assert.equal(t.s.estTotal(),5000000);
  assert.equal(t.s.continuation.slices,1);
  slice(250); assert.equal(budget(),640000);
  slice(1000); assert.equal(budget(),640000);
  slice(1001); assert.equal(budget(),320000);
  slice(1001); slice(1001); assert.equal(budget(),100000);
  slice(1001); assert.equal(budget(),100000);
  assert.equal(t.s.logs.filter(l=>l.startsWith('[dfs]')).length,0);
  slice(10000); assert.equal(t.s.logs.filter(l=>l.startsWith('[dfs]')).length,1);
  slice(500); assert.equal(t.s.logs.filter(l=>l.startsWith('[dfs]')).length,1);
  for (let i=0;i<12;i++) slice(1);
  assert.equal(budget(),50000000);
  const count=t.workers[0].messages.length;
  slice(10,{finished:true,progress:1,solutions:1,answer:{links:[2,8]}});
  assert.equal(t.s.result.status,'complete'); assert.equal(t.s.progress(),1);
  assert.equal(t.workers[0].messages.length,count);
  assert.ok(t.workers.every(w=>w.terminated));
});

test('slice override, default minimum, stop during notification and stale replies', () => {
  for (const [options,expected] of [[{},200000],[{slice_steps:1},1]]) {
    const t=continuation(options,10);
    assert.equal(t.workers[0].messages.at(-1).budget,expected);
    const job={...t.s.slots[0].job}, count=t.workers[0].messages.length;
    t.s.onChange=s=>s.stop();
    t.reply(0,{direction:6,steps:11,progress:0.3,est_total:null,elapsed_ms:20,finished:false});
    assert.equal(t.s.result.status,'stopped'); assert.equal(t.s.estTotal(),null);
    assert.equal(t.workers[0].messages.length,count);
    t.workers[0].emit({...job,finished:true,progress:1,solutions:99});
    assert.equal(t.s.result.status,'stopped'); assert.equal(t.s.progress(),0.3);
    assert.ok(t.workers.every(w=>w.terminated));
  }
});

async function realContinuation(url, unbudgeted=false, reuse_worker=false) {
  const workers=[], progress=[], budgets=[]; let scheduler, timer;
  try {
    const result=await new Promise((resolve,reject)=>{
      scheduler=new DFSScheduler({url,options:{direction:'race',threads:reuse_worker ? 1 : 8,reuse_worker,cut:25,slice_steps:1},
        workerFactory:()=>{
          const thread=new Worker(new URL('./dfs-worker.mjs',import.meta.url));
          const worker={postMessage(message) {
            if (message.type==='resume') {
              budgets.push(message.budget);
              if (unbudgeted) {const {budget,...rest}=message; message=rest;}
            }
            thread.postMessage(message);
          }, terminate() {this.terminated=true; return thread.terminate();}};
          thread.on('message',data=>worker.onmessage?.({data}));
          thread.on('error',error=>worker.onerror?.(error));
          workers.push(worker); return worker;
        },onChange(s) {
          if (s.progress()!==null) {
            progress.push(s.progress());
            assert.equal(s.estTotal(),s.continuation.report.est_total);
          }
          if (s.result) resolve(s.result);
        }});
      timer=setTimeout(()=>reject(Error('DFS continuation timed out')),180000);
      scheduler.start();
    });
    assert.equal(result.status,'complete',result.error);
    assert.equal(result.started_directions,8);
    assert.equal(workers.length,reuse_worker ? 1 : 8);
    assert.ok(workers.every(w=>w.terminated));
    return {result,progress,budgets,slices:scheduler.continuation?.slices};
  } finally {
    clearTimeout(timer); scheduler?.stop();
    await Promise.all(workers.map(w=>w.terminate()));
  }
}

test('worker_threads: real wasm sliced continuation agrees with an unbudgeted resume', {timeout:360000}, async t => {
  const urls=await readFile(new URL('./boards.txt',import.meta.url),'utf8');
  const url=urls.split('\n').find(line=>line.startsWith('seed17-20-mixed ')).split(/\s+/)[1];
  const sliced=await realContinuation(url);
  assert.ok(sliced.slices>=2,`only ${sliced.slices} slices`);
  assert.equal(sliced.budgets[0],1);
  assert.ok(sliced.progress.length>=2);
  sliced.progress.forEach((value,i)=>{
    assert.ok(value>=0 && value<=1);
    if (i) assert.ok(value>=sliced.progress[i-1]);
  });
  const single=await realContinuation(url,true);
  assert.equal(single.slices,1);
  const reused=await realContinuation(url,true,true);
  for (const key of ['direction','steps','solutions','answer','memo_hits','memo_stores'])
    for (const other of [single,reused]) assert.deepEqual(sliced.result[key],other.result[key],key);
  t.diagnostic(`${sliced.slices} budgeted slices; ${sliced.progress.length} progress reports; `+
    `${sliced.result.steps} steps; ${sliced.result.solutions} solution(s); unbudgeted resume agrees`);
});
