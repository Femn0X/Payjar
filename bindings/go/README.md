# Go SDK (experimental)

Build the native C SDK, then link the cgo wrapper. Linux example from repo root:

```sh
cargo build --release --manifest-path bindings/c/Cargo.toml
export CGO_ENABLED=1
export CGO_LDFLAGS="-L$PWD/bindings/c/target/release"
export LD_LIBRARY_PATH="$PWD/bindings/c/target/release"
(cd bindings/go && go test ./...)
```

Run, RunStatements and RunWorkspace return a Result and a Go error for host
failures. A nonzero Result.Kind indicates a Payjar error. The engine is created,
run and freed on one OS thread; each call has independent state. This is the
restricted SDK, not a full native CLI engine. Use PJC named targets for
mixed-language projects requiring full native imports.
