# Experimental Payjar WASI runner

Standalone WASI Preview 1 command module using the existing restricted Rust SDK.
Build with nightly Rust and a rebuilt unwinding standard library (the same
exception-handling requirement as the browser SDK). Requires a WASM runtime
with modern WebAssembly exception handling, initially Wasmtime 44.

```sh
rustup toolchain install nightly --component rust-src --target wasm32-wasip1
RUSTFLAGS='-Cpanic=unwind -Cllvm-args=-wasm-use-legacy-eh=false' \
  cargo +nightly build -Zbuild-std=std,panic_unwind \
  --manifest-path bindings/wasi/Cargo.toml --target wasm32-wasip1 --release
wasmtime run -W exceptions=y bindings/wasi/target/wasm32-wasip1/release/payjar-wasi.wasm \
  --statements --eval 'println(42);'
```

A host can preopen a directory to let the runner read a chosen program file.
Guest filesystem, networking, package installation and native modules remain
unavailable. The --input option provides buffered text rather than interactive
stdin. Output is emitted at the end of execution. Exit status 1 reports a failure,
2 reports command syntax errors, and explicit guest exit codes 0..255 are
preserved (other codes map to 1). The engine is not an untrusted-code sandbox.
CI must pass actual Wasmtime execution before claiming runner support.

## Run an offline pjpm workspace

After explicitly installing dependencies with pjpm, use `pjpm export-workspace src/main.pj -o bundle.json`. With the bundle stored in a directory preopened by Wasmtime, pass `--workspace /host/path/bundle.json` to the runner. The bundle contains Payjar source only; it is not an executable archive or a filesystem grant. The runner checks schema and source limits before resolving imports.
