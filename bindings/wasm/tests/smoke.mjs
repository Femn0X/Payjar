// The same assertions run in Node and in a real browser.
function eq(actual, expected) {
  if (actual !== expected) throw new Error(`expected ${JSON.stringify(expected)}, got ${JSON.stringify(actual)}`);
}
function output(result, expected) {
  try {
    eq(result.stdout, expected);
    eq(result.stderr, '');
  } finally { result.free(); }
}
function fails(run, kind, expectedOutput = '') {
  try {
    const result = run();
    result.free();
  } catch (error) {
    eq(error.name, 'PayjarError');
    eq(error.kind, kind);
    eq(error.stdout, expectedOutput);
    if (!error.message) throw new Error('missing diagnostic');
    return error;
  }
  throw new Error(`expected ${kind} failure`);
}

export function smoke(PayjarEngine, exampleSource) {
  const engine = new PayjarEngine();
  const second = new PayjarEngine();
  try {
    if (!PayjarEngine.version()) throw new Error('missing version');
    output(engine.run(exampleSource), 'Hello, Payjar!\nWelcome to the Payjar IDE\n');
    output(engine.runStatements('let x:Int = 40;'), '');
    output(engine.runStatements('x = x + 2; println(x);'), '42\n');
    output(second.runStatements('let x:Int = 7; println(x);'), '7\n');
    fails(() => engine.run('#'), 'lex');
    fails(() => engine.run('println(1);'), 'parse');
    fails(() => engine.runStatements('println(42); sqrt(-1);'), 'runtime', '42\n');
    fails(() => engine.runStatements('readFile("missing");'), 'unsupported');
    fails(() => engine.runStatements('readln("input");'), 'unsupported');
    eq(fails(() => engine.runStatements('exit(7);'), 'exit_requested').exitCode, 7);
    output(engine.runStatements('try { throw "boom"; } except (e) { println(e); } finally { println("done"); }'), 'boom\ndone\n');
    output(engine.runStatements('println(x);'), '42\n');
    engine.configure(false, 'hello\n');
    output(engine.runStatements('let answer:String = readln("input: "); println(answer);'), 'input: hello\n');
    output(engine.runWorkspace('main.pj', JSON.stringify({
      'main.pj': 'import "lib/helper.pj"; public class main(@self) { println(double(21)); }',
      'lib/helper.pj': 'func double(n:Int) -> Int { return n*2; }',
    })), '42\n');
    fails(() => engine.runWorkspace('main.pj', JSON.stringify({'main.pj': 'import "../bad.pj"; public class main(@self) {}'})), 'unsupported');
    const allowed = JSON.stringify({Demo:['double']});
    const hostCode = 'println(hostCall("Demo", "double", [21]));';
    fails(() => engine.runStatements(hostCode), 'unsupported');
    output(engine.runWithHost(hostCode, true, allowed, request => {
      const call = JSON.parse(request);
      eq(call.package, 'Demo');
      eq(call.function, 'double');
      return JSON.stringify(call.args[0] * 2);
    }), '42\n');
    fails(() => engine.runStatements(hostCode), 'unsupported');
    fails(() => engine.runWithHost('hostCall("Demo","double",[9007199254740993]);', true, allowed, () => {
      throw new Error('unsafe integer should not reach callback');
    }), 'runtime');
    engine.setStepLimit(100);
    const limited = fails(() => engine.runStatements('println(7); while (1) {}'), 'runtime', '7\n');
    if (!limited.message.includes('step budget')) throw new Error('missing step budget diagnostic');
    output(engine.runStatements('println(42);'), '42\n');
    engine.setStepLimit(undefined);
    engine.reset();
    const resetResult = engine.runStatements('println(x);');
    try {
      if (!resetResult.stderr.includes('Undefined variable')) throw new Error('reset did not clear variables');
    } finally { resetResult.free(); }
    output(second.runStatements('println(x);'), '7\n');
  } finally {
    engine.free();
    second.free();
  }
}
