# Payjar SDK migration: native foundation (draft)

Baseline: main at `8083785741a2da0f5b680da5b0a5e926a8adc07a`. Repository tree is not truncated. The current native CI run [45683900450](https://github.com/Femn0X/Payjar/actions/runs/45683900450) reported success for Linux compile/tests, both Windows builds, and five assembly targets; macOS was cancelled, so the overall run failed. No local Rust toolchain or clone network access was available during this change. New tests are unverified until CI runs.

## Existing architecture

- Cargo package Payjar 1.5.0 (edition 2024) previously had only an explicit binary. `src/main.rs` owns REPL, CLI dispatch, worker thread and GUI pump.
- `lexer.rs` tokenizes, `parser.rs` builds `AstNode` and flattens the mandatory main body. `mod.rs` contains `Env`, `Scope`, runtime values, task state and AST evaluation. Rc/RefCell makes the environment single-threaded.
- Built-ins dispatch by function and class name in `builtins.rs`; `sqlite3.rs` has a thread-local connection pool (not per engine). GUI uses an eframe channel and main-thread event loop. `os` and `system` access process state; network uses TCP, rustls/native roots and external HTTPS fallback. Time, randomness, terminal input, file/JSON/hash reads and writes access host services.
- Lexer/parser and many built-ins call process::exit. Existing language try/except uses Rust catch_unwind, inconsistent with the original release panic=abort. A process-global panic hook was installed in Env::new. Unwinding may leave a nested scope active.
- `package_manager.rs` resolves local init.pj first, then pjpm.lock and .pjpm/packages; existing CLI may launch pjpm sync via Python or a process. `pjpm.py` handles manifest, registry and dependency operations. Imports of non-Payjar libraries need bridges, not synthetic exports.
- `react-ide/src/components/Editor.tsx` instantiates PJRT from `react-ide/payjar.ts` per run, passes workspace files and uses window.prompt. That file implements its own lexer, parser, interpreter. Browser migration needs workspace module resolution and an input adapter, not a second new interpreter.
- asm/jit/asm_vm/asm_native are existing experimental backend code. Native emitter/VM tests, lexer unicode tests, package manager tests, scope tests, and Python pjpm tests exist.

## This draft

The binary imports the library's existing interpreter rather than compiling a second module tree. The first native Rust facade retains an Env, captures stdout/stderr per execution, exposes configuration, reset, file execution and version, and reports errors from the lexer/parser and reachable legacy built-ins without their process exit terminating the host. A scoped thread-local capture is a transitional bridge, not the intended portable host trait. The CLI keeps its native terminal and process behavior, with release unwinding enabled. No public eval method until expression parsing is defined.

Use complete programs with run; run_statements uses the REPL wrapper. Example:

```rust
use payjar::Payjar;
let mut engine = Payjar::new();
let result = engine.run_statements("println(\"Hello from Payjar!\");")?;
assert_eq!(result.stdout, "Hello from Payjar!\n");
# Ok::<(), payjar::PayjarError>(())
```

The embedded profile explicitly rejects terminal input, source-level filesystem, OS/process/environment, time, randomness, network, GUI, SQLite and external package imports. Host-selected run_file is not a grant to the guest. The raw payjar module remains CLI-oriented and is NOT the embedding boundary. Some existing scope errors are stderr diagnostics without abort, as in the CLI. This is not a security sandbox: stack exhaustion, infinite loops, memory exhaustion, cyclic values, and panic-abort builds are not handled. Do not execute untrusted source. There are no portable resource limits yet.

## Next reviewable milestones

1. Run existing CI and new SDK tests; confirm release exception semantics, error recovery and output compatibility. Extend tests for native CLI and nested exceptions; resolve any failures before merging.
2. Replace panic/exit-driven control flow with explicit results and scoped error propagation. Move output, input, module resolution and capabilities into per-engine host services. Isolate SQLite state. Split native-only code using target-specific optional dependencies; preserve native CLI behavior.
3. Build wasm32-unknown-unknown; enable browser randomness only with a deliberate adapter. Use wasm-bindgen, structured JS errors, persistent sessions and real browser tests. Native GUI, SQLite, TLS roots/ring, external process execution, tempfile and blocking std I/O require audit and isolation. No browser support claimed yet.
4. Build wasm32-wasip1 with host preopens, stdio and arguments; prohibit process spawning. Test with Wasmtime including denied paths.
5. C ABI, Python/PyO3 and JS/TS wrappers around the same API only after error propagation and ownership are sound.
6. Replace PJRT execution in the IDE with WASM in a worker; keep editor/workspace state and add cancellation, reset and input handling.
7. Add platform-specific execution CI, release workflows gated on explicit configuration, and SDK/module docs. No release or publishing from this branch.

## Verification commands (not executed locally)

```sh
cargo test --lib
cargo test --test sdk_native
cargo test --release --test sdk_native
cargo run --bin Payjar -- examples/hello.pj
python3 -m unittest discover -s tests -p 'test_pjpm.py'
```

No WASM/WASI builds or bindings are included in this draft; dependency features remain unchanged.

## Perch follow-up

Native build and test workflow [46280784911](https://github.com/Femn0X/Payjar/actions/runs/46280784911) passed all nine build/test jobs at d6f5010; release was skipped. Perch returned probabilistic findings, not confirmed vulnerabilities. This follow-up replaces stderr-derived failure messages with direct diagnostics, distinguishes intentional language exceptions from internal panics, parses statement fragments without string wrapping, and addresses verified arithmetic and UTF-8 edge cases. Native random sampling now supports the full signed integer domain without overflow or modulo bias. Negative sleep durations are rejected; REPL terminates on stdin EOF. Regression tests are added, but these new changes require a fresh CI run.

MD5/SHA-1-style legacy cryptographic APIs (where present) must not be used for authentication or password storage; removing hash algorithms would break existing source. Native OS command execution and arbitrary networking are intentional trusted CLI features, not available in the restricted SDK. These require explicit capability boundaries and a separate review rather than silently deleting them. Scanner results remain open until a new scan validates the changes.

## Headless feature isolation

The default `native-cli` feature still enables desktop, database, network, native random and host integration. `cargo test --no-default-features --lib --test sdk_native` tests the shared headless engine without those optional dependencies. Native-only dependencies are declared under a non-WASM target condition. Package subprocess synchronization, native module implementation, filesystem built-ins and GUI entry points are excluded from headless builds. Unavailable guest modules produce explicit SDK errors; native CLI behavior remains under its default features.

`PayjarConfig::input("first line\\nsecond line\\n")` provides deterministic per-run standard input without reading the embedding process's terminal. No input is granted by default. Output is still captured through the scoped SDK adapter; the native CLI uses its own terminal. Host file selection remains available via run_file on native targets; browser builds reject it.

The new portability workflow runs debug and release headless SDK tests and checks the library for wasm32-unknown-unknown and wasm32-wasip1. **Compile checks are not execution support.** The current SDK and language exceptions still rely on Rust panic unwinding; stable WebAssembly targets may abort rather than unwind. No browser bindings or standalone WASI runner are exposed yet. The next required step is an explicit Result/control-flow migration or a verified target-specific unwinding design. These changes do not claim portable execution until real target execution tests pass.

## Experimental browser binding

Both headless WASM targets passed compile checks in [workflow 46281979061](https://github.com/Femn0X/Payjar/actions/runs/46281979061). The subsequent binding crate uses wasm-bindgen with a nightly-built unwinding standard library to investigate WebAssembly exception handling while preserving the original interpreter. It rejects abort-only builds. See [bindings/wasm/README.md](../bindings/wasm/README.md). Node and real Chromium regression tests cover the existing hello example, isolated persistent engines, structured failure and recovery, language exceptions, input, and reset. This is not yet a claim that browser execution passes; the separate workflow must validate it. No npm publishing or IDE migration is included.

## Scan follow-up at 6ee6c6d

The original browser workflow passed Node and Chromium execution tests, including language error recovery. All 15 build/test jobs passed, but the Perch PR summary reported 38 issues across 106 methods. The check output also includes refactoring suggestions; these are not proof of distinct exploitable vulnerabilities.

This follow-up addresses verified defects: list pop bounds, exact integer ordering, invalid clamp bounds, malformed string/comment/template handling, JSON pretty-argument handling and bounded serialization of recursive values. The test HTTP server now sends generic plain-text failure responses. JSON serialization is capped at 128 levels; this is a documented resource limit, not a complete sandbox.

Remaining review items include native process/environment APIs, native networking, legacy MD5 compatibility, large interpreter dispatch functions and complete portable explicit error propagation. Native shell and networking capabilities are intentionally available to trusted CLI programs but unavailable to the restricted SDK. These require explicit design review; no scanner exemptions or suppression were added. New tests require fresh CI validation.

## Architectural cleanup

At commit 9761695 all 15 build/test jobs and the four added edge-case tests passed; the Perch PR summary nevertheless reported 40 findings, with four marked fixed and one reported again. The next refactoring separates built-ins into capability-specific modules and keeps the existing public dispatch names. General built-ins delegate strings, reflection and filesystem functions; math exponentiation and JSON serialization share implementations. The expression evaluator now lives in a separate module with dedicated index, arithmetic, logical, construction and member helpers. Type parsing uses one pointer-suffix loop. Try/except/finally scope restoration now also covers exceptions thrown by an exception handler, and internal panics are no longer treated as catchable language errors. Two regression tests exercise those semantics.

The work deliberately retains native MD5 and privileged CLI operations for compatibility; they remain security review items and are not enabled as new embedding capabilities. This is a staged refactor, not a complete conversion to Result-based evaluation. The existing native and WASM test suites must remain green; no scanner exemptions are being added.

### Native correctness follow-up

Native calendar formatting now uses a correct Gregorian UTC conversion for negative timestamps and leap days; the previously stubbed `time.timestamp` parses the documented 19-character UTC timestamp format. Filesystem failures and terminal I/O failures are no longer silently ignored. Base64 byte encoding rejects out-of-range values. Integer sums preserve precision using an i128 accumulator, promoting to Float only when necessary.

Native network helpers use the existing URL parser, validate ports and content types, propagate subprocess and socket failures, and bound TCP/HTTP response bodies (64 KiB TCP, 16 MiB raw HTTP and curl). Local and private destinations remain available to trusted CLI code; this is not a general SSRF mitigation or a sandbox. The existing OS environment mutation and intentional shell interface still require an explicit capability design before any wider embedding use. No new dependencies are introduced.

## WASI command adapter

The headless SDK is now used by a standalone WASI Preview 1 runner at [bindings/wasi](../bindings/wasi/README.md). It supports selected source files through preopened directories, inline code, statement fragments, buffered input and captured output with explicit exit status. CI uses Wasmtime and an unwinding standard library to validate real execution. The guest capability policy stays restricted. The prior 15 jobs passed at 6ce61cd; Perch remained failing (73 findings in 142 methods). Security review remains open and no release is authorized.

## Native C ABI

The C adapter at [bindings/c](../bindings/c/README.md) exposes opaque, thread-affine engines and independently owned result handles. ABI version 1 uses explicit length-delimited UTF-8, numeric error categories and a separate guest exit code. The adapter catches Rust unwinds at the boundary, checks null inputs and UTF-8, and never requires the foreign allocator to free Rust data. Invalid or dangling foreign pointers remain a caller contract; allocation failure and hard traps are not recoverable. A real compiled C client is included in CI. The Python wrapper will use this ABI without a second interpreter.

## Python SDK

The Python package in [bindings/python](../bindings/python/README.md) calls the actual C library through ctypes. It provides typed output, structured exceptions, file execution selected by the host, persistent state, explicit reset/configuration and thread-affine context management. The integration workflow builds the native library on Linux, macOS and Windows and executes the Python suite on each. Native wheel bundling and publication remain pending. The WASI adapter's first CI execution under Wasmtime passed at 7b5a30c.

## JavaScript and TypeScript package

The private development package @payjar/sdk is assembled from the real generated browser and Node WASM bindings by bindings/wasm/build-npm.mjs. Its typed wrapper copies output before freeing native result handles, normalizes structured errors, supports isolated engines, and provides explicit disposal. CI packs it, installs the resulting tarball into an independent consumer, runs Node execution tests and checks TypeScript declarations. The direct browser binding is already tested by Chromium; packaged browser integration and the IDE migration remain to be verified. No npm publishing occurs. Existing IDE workspace imports are not yet supported by the restricted runtime, so the legacy IDE is intentionally unchanged until a virtual package resolver is implemented.

## Virtual workspace resolver

The host can supply a string map through Rust `run_workspace` or WASM/JS `runWorkspace`. Quoted local imports resolve relative to the importing file (leading `/` means virtual root); named packages may resolve to `name/init.pj` with a matching package declaration. Builtins retain priority. Libraries may define functions, classes and enums but not main. The graph is parsed before installation; missing files, cycles, root escapes and excessive depth/count are rejected. Imports are deduplicated within each run; definitions are flat, aliases expose functions, and classes remain flat as in native packages. Existing plain run APIs still deny external imports. No filesystem, package installation or network access is added. Real Rust and WASM regression tests cover this path.

## React IDE runtime migration

The existing editor now calls the packaged Rust WASM SDK from a dedicated worker with one fresh engine per run. Workspace imports use the Rust in-memory resolver; program input is supplied before running, and output is captured at completion. The stop button and 20-second timeout terminate the worker, not a fully resource-limited sandbox. The IDE workflow builds the actual runtime and production Vite app, then exercises the default multi-file project, input, exact integer arithmetic, missing/escaping imports, cancellation and recovery in Chromium. The historical TypeScript interpreter remains in the repository but is no longer used for execution. Generated dist/APK assets are not updated in source; CI emits the fresh browser build. Tauri/mobile, remaining package adapters, and release/security review are pending.

### IDE cancellation test correction

At 0033643 the Rust WASM build and Vite production build succeeded. Chromium reached the cancellation test after passing workspace, input and precision checks, but the test supplied `while 1 { pass; }`, which violates the Rust parser's parenthesized loop grammar. The test now first executes a finite loop, then runs `while (1) {}` and waits for a real worker-ready execution notification before clicking Stop. No test is skipped and no interpreter grammar or timeout is weakened. The updated CI run must verify the correction.

## pjpm offline source export

`pjpm export-workspace src/main.pj -o workspace.json` snapshots project .pj files and exact locked, already-installed Payjar packages under virtual `name/init.pj` paths. It does not install, execute build adapters, or access the network. Cache source markers must match the lock; this validates recorded identity, not the integrity of every extracted file. Local packages take precedence. Foreign-language packages fail explicitly, rather than pretending their source can be evaluated by Payjar. Source count/size limits, path validation, symlink rejection for sources, and exclusive output creation reduce accidental export risks. Review the bundle before sharing, since it includes project source code.

The exported schema-1 source bundle can now be opened in Studio or passed to the WASI runner with `--workspace`. Both consumers honor the selected entry and reject unsupported schemas or oversized bundles. Tests generate actual pjpm bundles from a local installed-cache fixture and execute them through the production browser IDE and Wasmtime. This is offline source portability, not a cross-language package bridge or browser registry installer.

### Native workspace bindings

The C ABI gains an additive `pj_run_workspace` entry point accepting a UTF-8 source-map JSON and entry path. Its return and allocation contract is identical to `pj_run`; old symbols are unchanged. Python detects the optional new symbol and exposes `run_workspace`, while retaining compatibility with older ABI-v1 libraries for single-source execution. C and Python integration tests verify imported package execution. The Studio bundle test waits for durable selected-file UI state rather than a transient autosave notification.

## Explicit host package capabilities

`HostPackages` registers named Rust callbacks explicitly on an engine. Guest `hostCall("Demo", "double", [21])` can invoke only a registered pair; default engines have no capabilities. Arguments and returns are JSON-compatible values with bounded conversion depth and node count, exact signed 64-bit integers, and explicit rejection of unsupported objects/tasks and non-finite floats. Registration does not load packages or execute installation scripts. This first adapter is an explicit host-call interface, not automatic foreign-language import syntax. Hosts must trust their registered callbacks; callback execution is not sandboxed or time-limited. Plain native CLI and default WASM/WASI engines have no registered callbacks.

The C ABI now exposes per-run allowlisted callbacks using JSON request/response data and explicit response lifetimes. Python exposes `run_with_host` over that ABI, blocks reentry into its active engine, maps Python exceptions to runtime errors and revokes capabilities after the run. The ordinary SDK execution path remains capability-free. Integration tests exercise actual Python callbacks, precision, errors, revocation and reentry denial. C and Python are host adapters; JavaScript callback registration, automatic foreign package import, and other language-specific adapters are not yet implemented.

The Node/browser WASM SDK now exposes the same per-run allowlisted host callbacks as Rust, C and Python. JavaScript integers outside Number's exact safe range are explicitly rejected at the bridge, while C/Python/Rust preserve signed 64-bit values. The package wrapper rejects synchronous engine reentry and disposal during callbacks. Tests cover callback execution and revocation in real C, Node and Chromium. Automatic foreign-language package imports, native loading of arbitrary registry libraries and general resource isolation remain deliberately unimplemented.

## Cooperative SDK resource limits

Restricted embedded execution now bounds individual source/input text to 1 MiB, workspace source text to 8 MiB / 512 files, captured output to 1 MiB total, recursive parser/evaluator/rendering depth to 48 and parser operator/member chains to 32. The optional `PayjarConfig::step_limit(Some(n))` charges statement/expression execution, iteration and range creation, resets every run, and returns a Runtime error with a Resource limit diagnostic. Existing native CLI behavior remains unrestricted; embedded constant folding is disabled so expression nodes are charged consistently. Large intermediate strings and range allocation have additional targeted guards. This is cooperative accounting, not an instruction counter, complete heap limit or security sandbox; host callbacks, expensive library operations, cyclic reference leaks, AST allocation and retained session state still require separate isolation. The browser worker retains its independent wall-clock timeout.

The cooperative step budget is also available through C `pj_engine_set_step_limit`, Python `set_step_limit`, JS/TS `setStepLimit` (unsigned 32-bit counts) and WASI `--steps`. These setters are optional and preserve the original ABI signatures. A full configure call replaces the previous configuration, so set the budget after configuring input/debug. Every execution gets a fresh budget. The test fixture for range allocation now calls it in a print expression, matching the existing parser grammar; the first Linux run passed the other 23 SDK tests but failed that malformed test.

## Release gate

Version tag pushes now produce build artifacts only; publication is separately requested through workflow dispatch, checks main ancestry and matching Cargo version, and requires successful exact-commit main CI runs plus a successful Perch check from the expected app. The release action creates a draft, never an automatically public release. The release environment should be configured with required reviewers by the repository owner. Pure Python tests cover fail-closed gate behavior. See [RELEASE_CHECKLIST.md](RELEASE_CHECKLIST.md). Registry publication and consolidated SDK release packages remain pending.

## Installable Python distribution

The Python SDK can now build platform-tagged wheels bundling the actual native library, with explicit library= and PAYJAR_LIBRARY overrides still supported. CI installs each platform wheel and runs the existing full integration suite without PAYJAR_LIBRARY. These are build-platform wheels, not certified manylinux or universal macOS wheels; no PyPI upload is enabled. The npm package now includes the MIT license, and Rust package metadata identifies the license/repository. The PJPM and PJC interface redesigns are intentionally separate from this SDK PR.

## SDK security review: workspace and capability boundaries

The resolver now validates canonical source-map keys, bounds path length and total import requests (including duplicate imports), and rechecks named package identity even if the same file was previously imported by a quoted path. The WASM JSON entry point rejects oversized workspace transport before parsing. Regression tests cover these cases and privileged built-in aliases. This is a targeted review, not a clean security audit: native CLI shell/network/environment capabilities remain intentionally privileged; the C ABI still requires valid caller pointers; resource accounting is cooperative and host callbacks are trusted. Perch remains enabled and outstanding findings still require review.

## Consolidated SDK distribution

The gated release workflow now records the verified exact-commit main CI run IDs, downloads the named SDK artifacts from those runs, verifies the expected artifact set and key files, and assembles payjar-sdk.zip plus SHA256SUMS. The archive contains its source commit, workflow run IDs and file hashes. It is attached only to a gated draft GitHub release. Unit tests use local fixture artifacts; the live GitHub artifact collection and draft release require successful security review and explicit tag dispatch and have not yet been executed. PJPM/PJC redesign is out of scope.

## Focused security pass

C engine ownership is now tracked on the creating thread and an exclusive lease is acquired before dereferencing an engine pointer. Reentrant run/reset/configure/limit operations return invalid argument; freeing an active engine is ignored. The compiled C callback regression tests these cases. This does not validate caller buffers, result pointers, or stale handles whose addresses have been reused. Source/input/path length limits are checked before reading C buffers. Host JSON conversion now limits cumulative string/key bytes to 8 MiB before cloning, in addition to the prior node/depth limits. Native HTTP response headers have a total 64 KiB cap and require complete CRLF lines; curl URL glob expansion is disabled. Local/private destinations are intentionally still available to the trusted native CLI, not the SDK. No scanner exemptions have been added.

PJPM's existing installation path also receives narrowly scoped safety fixes: registry responses have download caps, cache ancestors and marker symlinks are rejected, archive member paths must be portable and symlink entries and duplicate file targets are rejected. Validation happens before replacement of the installed version. This is not a full package-manager redesign or protection against concurrent malicious local filesystem mutation. Cached source markers are not per-file integrity proofs.


## Foreign runtime bridge reconciliation (PR #32)

The native CLI's external language runtime manager is enabled by the new
`foreign-runtime` Cargo feature (native-host + tempfile). The remote value
variant and evaluator dispatch are excluded from headless and WASM builds.
Restricted SDK sessions explicitly deny native import, worker startup and
worker requests, even in a native-feature build. HostPackages remains an
explicit host callback capability, not a way to discover or launch runtimes.
PJPM keeps foreign metadata separate from native locks; implicit sync checks
foreign cache readiness but does not execute foreign package build commands.
Explicit add/install/update can provision runtime packages. This is not a
sandbox and foreign code must be trusted. Reconciled CI and Perch review
are required before merge or release.
