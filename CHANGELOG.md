# Changelog

All notable changes to the PayJar project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.0.0/).

--- 

## [1.5.2] improve typeOf

## [1.5.3] - 2026-12-28

### Added

- Implement Python special-method interoperability for foreign objects, including `str`, `repr`, arithmetic, comparisons, bitwise operators and shifts.
- Add GitHub Actions CI for Rust tests, native CLI builds and foreign-runtime end-to-end tests.

### Changed

- Make `typeOf` return the concrete class name for user-defined object instances instead of the generic `object` label.
- Report Payjar list values, including empty and populated array literals, as `Array` through `typeOf`.
- Update the crate/package version to `1.5.3`.

### Tests

- Add regression coverage for `typeOf` with user-defined classes and array literals.
- Add Python `decimal.Decimal` end-to-end coverage for string conversion, representation, arithmetic and comparisons.
- Run Rust and foreign-runtime checks in GitHub Actions.

### Privacy

- Bundle Monaco Editor and its workers locally instead of using a CDN.
- Disable Android automatic backups and exclude app data from Android 12+ device-transfer rules.
- Add a local-workspace deletion control and update the website/in-app privacy notice. Studio remains account-free, ad-free and without analytics or cloud project storage.
- Test local editor initialization, third-party network requests, workspace deletion and backup configuration in CI.

## [1.5.1-2] - 2026-12-08 (release preparation)

### Added

- **Multilingual projects:** import project-local Ruby, PHP, C, C++, Go and Java modules with explicit runtime-qualified imports (`ruby:`, `php:`, `c:`, `cpp:` / `c++:`, `go:`, and `java:`).
- Persistent Ruby and PHP workers with remote object handles, function calls, collection operations and exception propagation.
- C, C++ and Go shared-library imports through the versioned native JSON/C ABI, with a public `payjar_native_bridge.h` header and example modules.
- Java 17+ worker supporting public constructors, methods, fields and collection operations on compiled project-local classes.
- Reverse execution through the new C++ RAII, Go cgo and Java JNI SDK bindings, alongside the existing C and Python SDKs.
- Full CLI-based reverse calls to named Payjar project targets via `PAYJAR_EXECUTABLE`; integration tests cover Payjar → Java/Go → Payjar → C.
- Explicitly approved native Rust registry packages can export `payjar_call_v1` through an isolated native ABI worker.
- Android App Bundle build workflow, including opt-in signing using protected environment secrets.

### Changed

- Separate managed Python packages, explicit interpreter-environment imports and locked registry package resolution. Explicit runtime selectors avoid ambiguous package names.
- Preserve foreign worker isolation, exact signed 64-bit integer transport and explicit approval for native package builds.
- Extend Linux integration CI to cover Ruby, PHP, C, C++, Go and Java imports, reverse SDK smoke tests and mixed-language project execution.
- Document runtime setup, native module compilation, SDK ownership rules and cross-language project layouts.

### Fixed

- Release remote Python/native object leases safely, preserving references held by other Payjar values.
- Recover from failed foreign workers for subsequent imports without silently reusing stale handles.
- Improve foreign import diagnostics, native ABI error handling and argument/return conversion regression coverage.
- Correct Android CI paths, SDK command-line tooling setup and Capacitor web runtime preparation.

### Compatibility and limitations

- The new language bridges are experimental. Local modules must be supplied or built explicitly; automatic RubyGems, Composer, Go module and Maven/Gradle installation is not included.
- Restricted embedded SDKs do not launch native foreign runtimes. Full mixed-language projects use separate CLI processes; runtime object handles and interpreter state are not shared across them.
- New Go and Java SDK calls use fresh engines and do not yet expose host callbacks. Existing C ABI v1 is unchanged.
- See [local language bridges](docs/LOCAL_LANGUAGE_BRIDGES.md), [compiled language bridges](docs/COMPILED_LANGUAGE_BRIDGES.md) and [native Rust packages](docs/rust-packages.md).

## [1.5.1-1] - WIP

- Replace the paid Perch release prerequisite with a mandatory free CodeQL and RustSec security workflow.
- Upgrade SQLite and egui dependencies to address RustSec advisories; remove the unused file-dialog dependency.
- Avoid duplicate pjpm branch-push CI and cache native Python SDK builds.

Will add yaml,toml buildin and change how to run PayJar programs 

## [1.5.0] - 2026-10-15

Version 1.5.0 changed Payjar from a tree walking Interpreter to a JIT Interpreter

## [1.4.0] - 2026-08-04

### Added

- Added a package-based module system for organizing PayJar code into reusable packages
- Added support for package files to declare a package and load local modules through imports
- Added example package layouts to demonstrate the new package workflow

### Changed

- Improved import resolution to support package-based module loading alongside built-in modules
- Updated the project documentation to describe package usage and project structure

### Fixed

- Fixed import-related issues that affected package loading and module resolution

## [1.3.0] - 2026-07-08

## Added

- new net built-in for http/https networking — `https://` URLs now do a real TLS handshake (via `rustls`, verified against the OS trust store) instead of failing; `http://` still works over plain TCP
- Tkinter-style GUI window builder: `gui.window`, `gui.addLabel`, `gui.addButton`, `gui.addEntry`, `gui.addCheckbox`, `gui.addSeparator`, `gui.show` — build a whole form out of widgets and open it as a *single* window instead of one window per component; classic `gui.alert`/`confirm`/`prompt`/`notify` dialogs are unchanged
- top-level `def`/`class` (and `public class`) definitions are now allowed outside of `main`, in any order, before or after it
- class names can be used as variable/parameter/field types, Java-style, e.g. `let r:Rect = new Rect(10, 10);`
- package files (`package foo;`) can now `import` built-in modules (`math`, `net`, `gui`, `io`, `sqlite3`, `random`, `regex`, `os`, `sys`) and use them directly
- template string interpolation (`${...}`) now evaluates full expressions — function calls, indexing, arithmetic, etc. (e.g. `${square(4)}`, `${result["key"]}`) — not just bare variable/field names

## Removed

- N/A

## Changed

- Optimisted Payjar by editing Cargo.toml &  all files in src
- `rustls` dependency pinned to a real published version (`0.23`, ring backend) instead of a nonexistent `0.24.0-dev.0`

## Fixed

- fixed Type checking
- fixed `net.get`/`net.getStatus`/`net.post` argument handling (previously indexed past the given argument count and referenced an undefined variable, so HTTP requests could crash or fail to compile)

## [1.2.0] - 2025-05-25

## Added 

- buildin modules like sqlite3,math,os,csv

## Changed

- removed pjrt and "replaced" it with pagackes example :
```text
  <package-name>/
  |- init.pj #the file that gets imported
  |- ... more file
  |<file>.pj #can import <package-main>  
```

## fixed

- fixed import error for built-in modules
- fixed error when trying to run a file that use'S gui built-in

## [1.1.0] - 2026-05-09

### Added

- **Rust rewrite** — the interpreter core (`payjar.rs`) has been rewritten in Rust for improved performance, memory safety, and easier cross-platform distribution
- New built-ins: `printerr`, `strLen`, `charAt`, `strSlice`, `strContains`, `strSplit`, `strTrim`, `strStartsWith`, `strEndsWith`, `toFloat`, `typeOf`, `indexOf`, `pow`
- File I/O built-ins: `readFile`, `writeFile`, `appendFile`
- `exit` built-in for controlled program termination
- `range` built-in for generating numeric ranges

### Changed

- Interpreter binary is now compiled via `cargo build --release` instead of `make all`
- Updated README to document all built-in functions in a reference table
- `payjar-info.txt` expanded into a structured built-in reference with descriptions

### Fixed

- N/A

---

## [1.0.1]

### Added

- `for-in` and `for-range` loops for iterating over lists and ranges
- Template string support using backticks (``` `${...}` ```) with embedded expressions
- Package loading logic (`pjrt`) capable of scanning directories for `.pj` files
- `readi` and `readf` built-ins for integer/float input
- Object field access and method lookup improvements
- `pjc` and `pjrt` utilities now respect `-d`/`--debug` flag

### Changed

- Parser rewritten to handle nested `else if` blocks and method definitions
- Runtime value system refactored with reference counting for better memory management
- Improved error messages during parsing and evaluation
- `makefile` updated to build both interpreter and runtime tools

### Fixed

- Crash when accessing undefined variables or list indices
- Scope resolution bugs with `let`/`const` declarations inside loops
- Several memory leaks in lexer and AST construction

---

## [1.0.0] - 2024-03-10

### Added

- Initial public release with basic interpreter supporting classes, functions, variables, I/O, arithmetic, conditionals, and loops
- Simple React‑based IDE for editing and running PayJar code

### Changed

- N/A

### Fixed

- N/A
