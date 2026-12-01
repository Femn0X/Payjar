import { readFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import { smoke } from './smoke.mjs';
const require = createRequire(import.meta.url);
const { PayjarEngine } = require('../pkg-node/payjar_wasm.js');
smoke(PayjarEngine, readFileSync(new URL('../../../examples/hello.pj', import.meta.url), 'utf8'));
console.log('Payjar Node WASM execution, state and error recovery passed');
