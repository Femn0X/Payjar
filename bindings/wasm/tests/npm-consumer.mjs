import assert from 'node:assert/strict';
import { createEngine, PayjarError } from '@payjar/sdk';
const a = await createEngine({ input: '42\n' });
const b = await createEngine();
try {
  assert.ok(a.version);
  assert.deepEqual(a.runStatements('let x:Int = readi("Number: "); println(x);'),
    { stdout: 'Number: 42\n', stderr: '' });
  assert.equal(b.runStatements('let x:Int = 7; println(x);').stdout, '7\n');
  assert.throws(() => a.runStatements('println(x); exit(7);'),
    error => error instanceof PayjarError && error.kind === 'exit_requested'
      && error.exitCode === 7 && error.output.stdout === '42\n');
  assert.equal(a.runStatements('println(x);').stdout, '42\n');
  a.reset();
  assert.equal(a.runStatements('let x:Int = 1; println(x);').stdout, '1\n');
} finally {
  a.dispose();
  b.dispose();
}
a.dispose();
assert.throws(() => a.runStatements('println(1);'), /disposed/);
console.log('Installed npm package execution and disposal passed');
