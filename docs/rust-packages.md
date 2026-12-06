# Importing Rust packages in Payjar

Rust registry packages can expose functions via a versioned C ABI. Ordinary Rust
libraries (including pygame 0.1.0) cannot be imported automatically. Use a package
that declares a native runtime and exports the ABI, such as pygame 0.1.1.

## Install and try pygame

From your Payjar project, using a current Payjar checkout and a Rust toolchain:

```sh
python3 pjpm.py add pygame@0.1.1 --approve-build
cargo run -- run
```

If the dependency already specifies 0.1.1, use
`python3 pjpm.py install --approve-build` instead. The older 0.1.0 lock
cannot be fixed by reinstalling the same version; change the version constraint.
Do not delete the lock or cache indiscriminately.

In your Payjar entry point:

```
import "rust:pygame" as pygame;
println(pygame.version());
println(pygame.init());
println(pygame.vec_length(3, 4));
```

Expected results are 0.1.1, 0, and 5 (numeric formatting may vary).
The release also exports vec_normalized, rect_collides and rect_contains.
It does not expose Surface or Event objects, create windows, or implement the
full Python Pygame API. If you also install PyPI Pygame, choose
`import "python:pygame" as pg;` and `import "rust:pygame" as native_game;`.
A bare foreign import with both a locked registry package and a managed
foreign alias of the same name is rejected as ambiguous; registry metadata
continues to select the native ABI for the explicit Rust import.

## Package authors

In Cargo.toml:
```toml
[lib]
name = "example"
crate-type = ["cdylib", "rlib"]
```

In pjpackage.toml (in addition to the v2 package fields):
```toml
[build]
adapter = "cargo"
[runtime]
adapter = "native"
library = "example"
```

Set package.language to rust. PJPM builds a host release cdylib with Cargo
only after explicit --approve-build, copies the platform library into
.pjpm-runtime, and writes .pjpm-bridge.json. The library name must match the
Cargo lib name. The native worker uses Python 3's standard-library ctypes
(PAYJAR_PYTHON can select the interpreter), not PyPI pygame. No extra Python
packages are required. Linux, macOS and Windows library names are supported;
cross-compilation and WebAssembly runtime imports are not supported.

Export a C ABI symbol named payjar_call_v1 with this signature:

```rust
type Reply = unsafe extern "C" fn(*mut std::ffi::c_void, *const u8, usize);
// In Rust 2024 use #[unsafe(no_mangle)], in Rust 2021 #[no_mangle].
pub unsafe extern "C" fn payjar_call_v1(
    data: *const u8, len: usize, reply: Reply,
    ctx: *mut std::ffi::c_void,
) -> i32 { /* implement JSON dispatch */ 1 }
```

The request is UTF-8 JSON: {"method":"function_name","args":[1,2]}.
Call reply synchronously exactly once with the supplied context and a valid
UTF-8 JSON result buffer; the worker copies it before returning. Return 0
for success, nonzero for an error (the JSON result should be an error string).
Do not retain input pointers or callback, and do not unwind across the C ABI.
JSON-compatible scalar, array and object values are supported; returned
arrays/objects use the existing remote Python handles. No automatic mapping
of arbitrary Rust structs, generics or methods is provided.

Native code runs in a separate worker process, not a security sandbox.
Only approve and import packages you trust. Builds and dynamic libraries
execute code with your account's permissions. Implicit interpreter sync does
not build native packages. If the cache is missing, install explicitly.
