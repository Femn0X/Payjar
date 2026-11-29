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
  function open() {
    if (!engine) throw new Error('Payjar engine is disposed');
    return engine;
  }
  function execute(method, ...args) {
    try {
      const result = open()[method](...args);
      try {
        return { stdout: result.stdout, stderr: result.stderr };
      } finally {
        result.free();
      }
    } catch (error) {
      throw normalizeError(error);
    }
  }
  return {
    version: NativeEngine.version(),
    run(source) { return execute('run', source); },
    runStatements(source) { return execute('runStatements', source); },
    runWorkspace(entry, files) { return execute('runWorkspace', entry, JSON.stringify(files)); },
    configure(options = {}) { open().configure(options.debug ?? false, options.input); },
    reset() { open().reset(); },
    dispose() {
      if (engine) {
        const previous = engine;
        engine = null;
        previous.free();
      }
    }
  };
}
