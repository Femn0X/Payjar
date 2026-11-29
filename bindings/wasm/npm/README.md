# Payjar JavaScript / TypeScript SDK

Private development package backed by the compiled Rust WebAssembly runtime.
The package includes the browser and Node builds; it is not published to npm.

```ts
import { createEngine, PayjarError } from "@payjar/sdk";

const engine = await createEngine({ input: "42\n" });
try {
  const result = engine.runStatements('println(readi("Number: "));');
  console.log(result.stdout);
} catch (error) {
  if (error instanceof PayjarError) console.error(error.kind, error.output.stderr);
  else throw error;
} finally {
  engine.dispose();
}
```

The browser and Node entries select their respective generated WASM modules
through conditional exports; explicit /browser and /node imports are also
available. Use a bundler that handles WebAssembly asset URLs or serve the
packaged browser assets over HTTP. Requires modern WebAssembly exception
handling. Input is buffered; omitted input denies guest terminal reads.
Execution is synchronous, does not have resource limits, and is for trusted
source only. Use a separate worker for UI responsiveness.

## Host callbacks

`engine.runWithHost('println(hostCall("Demo", "double", [21]));', { Demo: { double: n => n * 2 } }, { statements: true })` exposes only the supplied synchronous functions for that run. Callbacks return JSON data, not promises. JavaScript Number cannot preserve all 64-bit integers; unsafe integer arguments or results are rejected, rather than silently rounded. Host callbacks have host privileges and must be trusted. They cannot re-enter or dispose of the active wrapped engine.
