// Browser-worker bridge; the production worker and prebuilt wasm run unchanged.
import {parentPort, workerData} from 'node:worker_threads';
globalThis.self = globalThis;
globalThis.postMessage = data => parentPort.postMessage(data);
parentPort.on('message', data => {
  if (workerData?.stall === data.type) return;
  self.onmessage({data});
});
await import('../www/worker.js');
