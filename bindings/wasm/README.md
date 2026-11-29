# Experimental Payjar WebAssembly SDK

This crate uses the same Rust interpreter as the CLI. It does not duplicate language execution in JavaScript. No npm release is published. This is a draft until the Node and Chromium execution checks both pass.

The existing interpreter uses Rust unwinding for language exceptions. The distributed stable WASM standard library normally uses abort, which would break recovery, so the binding deliberately requires nightly Rust and a standard library rebuilt with exception handling. See [Rust target documentation](https://doc.rust-lang.org/nightly/rustc/platform-support/wasm32-unknown-unknown.html#unwinding) and [wasm-bindgen panic handling](https://wasm-bindgen.github.io/wasm-bindgen/reference/catch-unwind.html). Node 24.15+ and current browsers supporting modern WebAssembly exception handling are the initial test environments.

From the repository root:

```sh
rustup toolchain install nightly --component rust-src --target wasm32-unknown-unknown
cargo install wasm-bindgen-cli --version 0.2.129 --locked
RUSTFLAGS='-Cpanic=unwind -Cllvm-args=-wasm-use-legacy-eh=false' \
  cargo +nightly build -Zbuild-std=std,panic_unwind \
  --manifest-path bindings/wasm/Cargo.toml --target wasm32-unknown-unknown --release
wasm-bindgen --target web --out-dir bindings/wasm/pkg-web \
  bindings/wasm/target/wasm32-unknown-unknown/release/payjar_wasm.wasm
wasm-bindgen --target nodejs --out-dir bindings/wasm/pkg-node \
  bindings/wasm/target/wasm32-unknown-unknown/release/payjar_wasm.wasm
```

Serve the generated browser files over HTTP with `application/wasm` for the WASM file.

```js
import init, { PayjarEngine } from "./pkg-web/payjar_wasm.js";
await init();
const engine = new PayjarEngine();
try {
  const result = engine.run('public class main(@self) { println("Hello from Payjar!"); }');
  try { console.log(result.stdout); } finally { result.free(); }
  engine.configure(false, "hello\\n");
  engine.reset();
} catch (error) {
  console.error(error.kind, error.message, error.stdout, error.stderr);
} finally {
  engine.free();
}
```

Use `runStatements` for fragments. `configure(debug?, input?)` changes future runs without resetting language state. Errors from the SDK are thrown as JavaScript Error objects with name PayjarError, kind, stdout, stderr and exitCode (null when not an explicit exit). Generated .d.ts files describe the exports; explicitly free engine and result handles when finished.

No guest filesystem, network, OS, SQLite, GUI, native randomness or external package imports are enabled. Input is supplied by the embedding host. This is not a security sandbox: stack exhaustion, infinite loops, memory exhaustion and hard WASM traps can terminate a module, and execution is synchronous. Run only trusted source; the IDE should ultimately use a worker and explicit resource limits. WASI remains a separate future adapter.

Run tests from bindings/wasm after generating bindings:

```sh
npm run test:node
npm install --ignore-scripts
npx playwright install chromium
npm run test:browser
```
