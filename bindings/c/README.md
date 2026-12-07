# Payjar C SDK (draft ABI v1)

Build the native library with the restricted runtime:

```sh
cargo build --release --manifest-path bindings/c/Cargo.toml
cc -std=c11 -Ibindings/c/include bindings/c/tests/smoke.c \
  -Lbindings/c/target/release -lpayjar_c -o /tmp/payjar-c-smoke
LD_LIBRARY_PATH=bindings/c/target/release /tmp/payjar-c-smoke
```

The generated artifacts include a shared and static library; filenames are
platform-specific (libpayjar_c.so, libpayjar_c.dylib, payjar_c.dll). Include
payjar.h and use pj_abi_version to check compatibility. On Windows link the
matching import library or load the DLL. No release packages are published.

Use the engine on its creating thread. Every run returns a result handle
containing a status, captured output, error text and optional exit code.
Copy returned bytes before freeing the result. Free all handles using
the library functions, never the host allocator. The library cannot validate
arbitrary foreign pointers or recover from allocation failure, stack exhaustion
or hard traps. It is not a sandbox and should execute only trusted code.

The additive ABI v1 `pj_run_workspace` accepts an entry path and a UTF-8 JSON object containing virtual source files (the `files` field of a pjpm workspace bundle). It uses the same result ownership rules. Older ABI v1 libraries may lack this new symbol; existing functions retain their signatures.

`pj_run_with_host` is an additive ABI-v1 function for explicitly allowlisted synchronous callbacks. See the header for response ownership and non-reentrancy requirements. Callback code executes with host privileges; do not expose untrusted functions or mistake the interface for a sandbox.

For C++17, include `payjar.hpp` for one-shot RAII wrappers with copied results.
See `tests/smoke.cpp`. For libraries imported from Payjar instead, implement
`payjar_native_bridge.h`; see [compiled language bridges](../../docs/COMPILED_LANGUAGE_BRIDGES.md).
