export class PayjarError extends Error {
  constructor(kind, message, output, exitCode = null) {
    super(message);
    this.name = 'PayjarError';
    this.kind = kind;
    this.output = output;
    this.exitCode = exitCode;
  }
}

function normalizeError(error) {
  if (error?.name === 'PayjarError' && typeof error.kind === 'string') {
    return new PayjarError(error.kind, error.message,
      { stdout: error.stdout, stderr: error.stderr }, error.exitCode);
  }
  return error;
}

export function wrapEngine(NativeEngine, options = {}) {
  let engine = new NativeEngine(options.debug ?? false, options.input);
  let executing = false;
  function open() {
    if (executing) throw new Error('Cannot reenter active Payjar engine');
    if (!engine) throw new Error('Payjar engine is disposed');
    return engine;
  }
  function execute(method, ...args) {
    const current = open();
    executing = true;
    try {
      const result = current[method](...args);
      try {
        return { stdout: result.stdout, stderr: result.stderr };
      } finally {
        result.free();
      }
    } catch (error) {
      throw normalizeError(error);
    } finally {
      executing = false;
    }
  }
  return {
    version: NativeEngine.version(),
    run(source) { return execute('run', source); },
    runStatements(source) { return execute('runStatements', source); },
    runWorkspace(entry, files) { return execute('runWorkspace', entry, JSON.stringify(files)); },
    runWithHost(source, packages, { statements = false } = {}) {
      const table = new Map();
      for (const [name, functions] of Object.entries(packages)) {
        const methods = new Map(Object.entries(functions));
        for (const fn of methods.values()) {
          if (typeof fn !== 'function') throw new TypeError('Expected host callback function');
        }
        table.set(name, methods);
      }
      const allowed = Object.fromEntries([...table].map(([name, methods]) => [name, [...methods.keys()]]));
      return execute('runWithHost', source, statements, JSON.stringify(allowed), request => {
        const { package: name, function: method, args } = JSON.parse(request);
        const fn = table.get(name)?.get(method);
        if (!fn) throw new Error('Host callback not registered');
        const result = fn(...args);
        return JSON.stringify(result, (_, value) => {
          if (typeof value === 'number' && (!Number.isFinite(value) || (Number.isInteger(value) && !Number.isSafeInteger(value)))) {
            throw new RangeError('Unsafe host number');
          }
          if (value === undefined || typeof value === 'function' || typeof value === 'symbol' || typeof value === 'bigint' || value instanceof Promise) {
            throw new TypeError('Host callback must return synchronous JSON data');
          }
          return value;
        });
      });
    },
    configure(options = {}) { open().configure(options.debug ?? false, options.input); },
    setStepLimit(steps) {
      if (steps !== undefined && (!Number.isInteger(steps) || steps < 0 || steps > 0xffffffff)) {
        throw new RangeError('steps must be undefined or an unsigned 32-bit integer');
      }
      open().setStepLimit(steps);
    },
    reset() { open().reset(); },
    dispose() {
      if (executing) throw new Error('Cannot dispose active Payjar engine');
      if (engine) {
        const previous = engine;
        engine = null;
        previous.free();
      }
    }
  };
}
