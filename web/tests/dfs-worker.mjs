// Run the production DFS worker and wasm in a Node worker thread.
import {parentPort} from 'node:worker_threads';
globalThis.self = globalThis;
globalThis.postMessage = data => parentPort.postMessage(data);
parentPort.on('message', data => self.onmessage({data}));
await import('../www/dfs_worker.js');
