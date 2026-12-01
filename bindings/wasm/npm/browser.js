import init, { PayjarEngine } from './pkg-web/payjar_wasm.js';
import { wrapEngine } from './engine.js';
export { PayjarError } from './engine.js';

let initialized;
export async function createEngine(options = {}) {
  // Share one module initialization among concurrent callers, but keep
  // interpreter state isolated. Retry initialization after a failed load.
  initialized ??= init().catch(error => {
    initialized = undefined;
    throw error;
  });
  await initialized;
  return wrapEngine(PayjarEngine, options);
}
