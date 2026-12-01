import native from './pkg-node/payjar_wasm.js';
import { wrapEngine } from './engine.js';
export { PayjarError } from './engine.js';

export async function createEngine(options = {}) {
  return wrapEngine(native.PayjarEngine, options);
}
