<div align="center">
  <img src="payjar-logo.png" alt="Payjar programming language logo" width="160" />

  # Payjar

  **One language. Many runtimes.**

  An experimental, open-source programming language with familiar Java/JavaScript-style syntax, a Rust-powered interpreter and bridges to other language ecosystems.

  [![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)
  [![Built with Rust](https://img.shields.io/badge/built%20with-Rust-orange.svg)](https://www.rust-lang.org/)
  [![Status: Experimental](https://img.shields.io/badge/status-experimental-yellow.svg)](#project-status)

  [Website](https://femn0x.github.io/Payjar/) · [Get started](#quick-start) · [Downloads](https://github.com/Femn0X/Payjar/releases) · [Examples](examples/) · [Contribute](CONTRIBUTING.md)
</div>

## Why Payjar?

Payjar explores how a small programming language can reuse existing ecosystems instead of rebuilding every library from scratch.

- **Familiar syntax:** classes, functions, loops, lists and template strings.
- **Rust-powered runtime:** a lightweight native interpreter.
- **Polyglot interoperability:** experimental imports from Python, Node.js and Lua, with additional project-local bridges for Ruby, PHP, C, C++, Go and Java.
- **Package management:** [PJPM](PJPM.md) manages Payjar packages and supported foreign dependencies.
- **Developer tools:** [Payjar Studio](react-ide/README.md) (React/Monaco, with a Tauri desktop option) and the [VS Code extension](extension/README.md).

## Hello, Payjar!

```text
public class main(@self) {
    println("Hello, Payjar!");
}
```

### One program, multiple ecosystems

For example, the native runtime can import Python's standard library:

```text
import urllib.parse as urls;

public class main(@self) {
    println(urls.urlparse("https://example.com").hostname);
}
```

Expected output: `example.com`. This example requires a compatible Python runtime. See the [foreign-language runtime bridge](#foreign-language-runtime-bridge-experimental) and its limitations before using third-party packages.

## Quick start

Download a suitable prebuilt CLI, if available for your platform, from [GitHub Releases](https://github.com/Femn0X/Payjar/releases), or build from source. For the source build, install Git, the Rust toolchain and Python 3.11+ (needed for project creation and dependency synchronization).

On Linux/macOS, from a terminal:

```bash
git clone https://github.com/Femn0X/Payjar.git
cd Payjar
cargo build --release
./target/release/Payjar run --bin hello
```

On Windows, use `target\\release\\Payjar.exe` instead of `./target/release/Payjar`. To create a new project, see [Running Programs](#running-programs).

## Documentation

| Resource | What you'll find |
| --- | --- |
| [Language features](#language-features) | Syntax and built-in APIs |
| [Examples](examples/) | Sample Payjar programs |
| [PJPM guide](PJPM.md) | Packages and dependencies |
| [Local language bridges](docs/LOCAL_LANGUAGE_BRIDGES.md) | Project-local integrations |
| [Compiled language bridges](docs/COMPILED_LANGUAGE_BRIDGES.md) | Native ABI adapters and SDKs |
| [Foreign standard libraries](docs/FOREIGN_STDLIB.md) | C, C++, Rust and Go standard-library subsets |
| [Payjar Studio](react-ide/README.md) | Browser-based IDE setup |
| [VS Code extension](extension/README.md) | Editor tooling |
| [Changelog](CHANGELOG.md) | Version history |
| [Contributing](CONTRIBUTING.md) | How to help |

## Project status

Payjar is experimental and under active development. APIs, syntax and runtime compatibility may change. Foreign bridges depend on separately installed runtimes and are not a security sandbox; browser execution does not necessarily support native integrations. See the detailed limitations below.

Feedback, reproducible bug reports and small contributions are welcome. If the project interests you, consider [starring the repository](https://github.com/Femn0X/Payjar) to follow its progress.

[Website privacy information](https://femn0x.github.io/Payjar/datenschutz.html).

---

## Language Features

- Class‑based, public/private methods, `this`/`self` support
- `main` entry point with `public class main(@self){ ... }`
- `let`/`const`/`var` declarations with block scoping
- Arithmetic operators (`+ - * / %`) and full comparison set (`== != < <= > >=`)
- `if` / `else` / `else if`, `while` loops, and C‑style `for` plus `for‑in` / `for‑range`
- First‑class functions with `def` and parameter lists
- Template strings (backtick literals) and normal string literals
- `println` / `print` and `readln` / `readi` / `readf` for I/O
- Lists, index access/assignment, and object creation with `new`

The language is intentionally small but expressive enough to build non‑trivial examples (see `examples/`).

---

### Generic classes

```payjar
public class Box<T> {
    private Val:T;
    public func init(value:T) -> Null { self.Val = value; }
    public func get() -> T { return self.Val; }
}

public class main(@self) {
    let box:Box<Int> = new Box(42);
    println(box.get());
}
```

Generic classes accept explicit type arguments (including multiple parameters).
Their legacy `(@self)` header is optional, and fields may omit `let`.
Type arguments specialize instance fields; initialized fields and field
assignments are checked at runtime. Uninitialized fields start as runtime null.
Parameterized variable declarations, ordinary assignments with a known
parameterized type, and conditional bindings check the instance's type
arguments. Like existing Payjar functions, method parameter and return
annotations are not a full static type checker. When a generic class is
constructed without explicit type arguments, the declared variable type
provides them (for example, `let box:Box<Int> = new Box(42);`). Generic
functions, bounds, and constructing type parameters inside a method are not
supported.

### Rust-style match

Use `match` to select the first matching arm. The subject is evaluated once,
and only the chosen arm runs. Expression arms produce a value:

```payjar
public class main(@self) {
    let score:Int = 2;
    let label:String = match score {
        0 => "zero",
        1 | 2 => "small",
        _ if score > 10 => "large",
        _ => "other",
    };
    println(label);

    match score {
        2 => { println("two"); }
        _ => { println("different"); }
    }
}
```

Patterns support integer, floating-point and string literals, qualified enum
variants (`Color.RED`), alternatives with `|`, optional `if` guards and the
wildcard `_`. Comparisons are type-aware (integers and floats are distinct;
boolean literals follow Payjar's existing integer representation). A final
unguarded wildcard is required. Expression arms are comma-separated; the final
comma is optional. Standalone matches also accept direct variable assignments
(`"a" => re = 1, _ => re = 0`) without braces or semicolons. Assignments
use comma separators and do not produce a value. Direct `throw` arms work
in both statement and expression matches, for example
`match code { 0 => 42, _ => throw "invalid code" }`. Only the selected arm
throws; uncaught exceptions stop execution with status 1, while `try/except`
can handle them and `finally` still runs. Uncaught runtime errors are red in
native terminals (plain text when redirected or when NO_COLOR is set;
FORCE_COLOR=1 enables color for redirected output). SDK errors stay plain.
Statement blocks accept
optional commas and propagate return/break/continue normally. Blocks are scoped.
Value-returning block expressions, binding/destructuring patterns, ranges and
the experimental integer assembly backend are not supported by this initial
implementation.

### Typed match results and conditional bindings

A match initializer can be stored in a typed variable or constant. The
selected result must match the declared type; a mismatch is a runtime type
error. Other arms are not evaluated.

```payjar
let re:Int = match 2 {
    1 => 10,
    2 => 20,
    _ => 0,
};

if (let x:Int == re) {
    println(x);
}
```

`if (let x:Type == expression)` evaluates the expression once and enters the
branch only if its runtime value has the requested type. The Rust-style
single-equals spelling (`if (let x:Type = expression)`) is also supported.
Neither spelling is an equality or truthiness test: zero is a valid Int.
The binding exists only inside the successful branch, can shadow an outer
variable, and is also supported in `else if` conditions. A failed type match
falls through to the next branch. The supported types include primitive
types, `Array`, typed lists (e.g. `Int*`), named classes and enum types.
An empty list satisfies any typed-list element constraint. Payjar represents
boolean literals as integers (0/1) and the existing lowercase `null` literal
as integer zero; `Null` matches an actual runtime null value, not integer zero.
The experimental integer assembly backend does not support conditional bindings.

## Built‑in Functions

| Function | Description |
|---|---|
| `print` | Print without newline |
| `println` | Print with newline |
| `printerr` | Print to stderr |
| `readln` | Read a line of input |
| `readi` | Read an integer from input |
| `readf` | Read a float from input |
| `toStr` | Convert value to string |
| `toInt` | Convert value to integer |
| `toFloat` | Convert value to float |
| `strLen` | Get string length |
| `charAt` | Get character at index |
| `strSlice` | Slice a string |
| `strContains` | Check if string contains substring |
| `strSplit` | Split a string by delimiter |
| `strTrim` | Trim whitespace |
| `strStartsWith` | Check string prefix |
| `strEndsWith` | Check string suffix |
| `readFile` | Read contents of a file |
| `writeFile` | Write contents to a file |
| `appendFile` | Append to a file |
| `exit` | Exit the program |
| `range` | Generate a numeric range |
| `typeOf` | Get the type of a value |
| `dir` | List visible names or an object's fields and methods |
| `indexOf` | Get index of element in list/string |
| `len` | Get length of list or string |
| `pow` | Raise a number to a power |

---

## Built‑in Modules

PayJar includes the following modules accessed via dot notation (e.g., `math.sin(x)`, `json.parse(str)`, etc.):

| Module | Description |
|---|---|
| `math` | Mathematical constants (pi, e, tau) and functions (sin, cos, sqrt, pow, etc.) |
| `cmath` | Complex number operations (complex, real, imag, abs, phase, polar, etc.) |
| `json` | JSON parsing and serialization (parse, stringify, readFile, writeFile) |
| `os` | Operating system functions (getcwd, chdir, listdir, mkdir, rename, etc.) |
| `sys` | System information (platform, arch, argv, exit, version, stdin, stdout, stderr) |
| `time` | Time and date operations (now, nowMs, sleep, sleepMs, format) |
| `base64` | Base64 encoding and decoding (encode, decode, encodeBytes) |
| `hash` | Cryptographic hashing (sha256, sha512, md5, sha256File) |
| `regex` | Regular expressions (test, match, matchGroup, findAll, replace, split, valid) |
| `random` | Random number generation (randint, random, randFloat, choice, shuffle) |
| `gui` | Graphical user interface (alert, confirm, prompt, notify) |
| `sqlite3` | SQLite database operations |
| `io` | Input/output functions (print, println, readln, readi, readf) |

---

## Runtime performance

The interpreter uses faster hash maps for its variable/function symbol tables and always applies a small, semantics-preserving integer constant-folding fast path. Pure integer expressions using `+`, `-`, and `*` are evaluated directly without allocating intermediate runtime values. Expressions involving variables, calls, floats, unsupported operators, or integer overflow continue through the normal interpreter, preserving its existing behavior (including integer-to-float promotion on overflow).

This optimization is automatic; no configuration change or environment variable is required. The former per-expression Cranelift JIT setup was removed because compiling a fresh native function for each tiny expression cost more than simply evaluating the expression.

Build with `cargo build --release`.

---

## Native assembly backend (experimental)

PayJar has a shared assembly-code-generation foundation in
`src/payjar/asm.rs`. It can emit GNU assembler source for x86-64 and AArch64
from pure integer-literal expressions using `+`, `-`, and `*`.

The generated function returns an `i64` using the target ABI's return
register (RAX on x86-64, X0 on AArch64). Unsupported AST nodes and integer
overflow are rejected so the existing interpreter remains the fallback.

A shared experimental bytecode VM lives in `src/payjar/asm_vm.rs`. It
supports integer locals, arithmetic/comparisons, `if`/`else`, `while`,
and `return`, with a portable reference executor. Its local-frame and
integer semantics are intentionally limited; unsupported programs must
continue through the existing interpreter.

This is still **not** native execution of the bytecode and is not yet a
replacement for the full interpreter or an executable native JIT. The broader
implementation plan, architecture notes, and milestones are in
[ASSEMBLY_BACKEND.md](ASSEMBLY_BACKEND.md).

## Building the Interpreter

Requires Rust toolchain (`rustup`/`cargo`):

```bash
cargo build --release
```

The binary will be placed at `target/release/Payjar`.

---

## Running Programs

Payjar now runs configured projects rather than arbitrary filenames. The native
executable is currently built as `Payjar` (use that name or install it as `PJC`).
Create a new project with Python 3.11+ available:

```bash
./target/release/Payjar new demo
cd demo
../target/release/Payjar run
```

A single `config.toml` declares package identity, binary/library targets and
dependencies. For example:

```toml
[package]
name = "demo"
version = "0.1.0"
default-run = "app"

[[bin]]
name = "app"
path = "main.pj"

[dependencies]
# Geometry = "1.0.1"
# MyLibrary = { path = "../MyLibrary" }

[build]
backend = "interpreter"
debug = false
```

Set `[build].debug = true` to print lexer tokens, import diagnostics and parse
status when running programs with `PJC run` or `PJC test`. Debugging is off by
default. An explicit build setting applies to both dev and release runs and
takes precedence over `[profile.dev].debug` or `[profile.release].debug`.
Omit `build.debug` to use those existing per-profile settings instead.
Debug output can include source literals; avoid enabling it for sensitive code.
This does not add native debug symbols or change portable build bundles.

Use `PJC run --bin app` to select a named binary, `PJC check` to parse configured
targets, and `PJC cli` to use the standalone REPL. `PJC run` synchronizes declared
registry dependencies automatically using the bundled PJPM client (Python
3.11+ required for dependency synchronization). Native compilation through
`PJC build` creates portable workspace source bundles rather than machine code; the interpreter remains the supported backend.
See [PJPM.md](PJPM.md) for dependency and compatibility details.

## Examples

The `examples/` directory contains sample programs:

- `hello.pj` – a "Hello, world!" program demonstrating basic syntax.
- `advanced.pj` – showcases classes, loops, I/O, and other language constructs.
- `examples/pack/` – a package example.

To run an example, declare it as a binary target in a project `config.toml` (the repository root config defines the example targets).

---

## Foreign-language runtime bridge (experimental)

Ruby, PHP, C, C++, Go and Java project-local modules are also supported through explicit runtime imports.
See [local language bridges](docs/LOCAL_LANGUAGE_BRIDGES.md) and [compiled language bridges](docs/COMPILED_LANGUAGE_BRIDGES.md) for setup, reverse SDKs, mixed-language projects and limitations.

Payjar can import installed Python, Node.js and Lua packages without package-specific
wrapper code. Native Payjar modules and built-in modules retain import priority.

From a project directory:

```bash
python3 /path/to/Payjar/pjpm.py init
python3 /path/to/Payjar/pjpm.py add python:pygame
python3 /path/to/Payjar/pjpm.py add npm:lodash
```

PJPM first checks the Payjar registry. When a package is absent there, it uses
actual PyPI/npm metadata (and LuaRocks search when available). If more than one
registry has the name, choose explicitly with `python:NAME`, `npm:NAME` or
`lua:NAME`. For example, `pjpm add python:pygame` selects PyPI unambiguously.
Exact version selection uses `NAME@VERSION`. Use `--as ALIAS` for a Payjar
identifier and `--module MODULE` when distribution and import names differ.
For instance, `pjpm add lua:luafilesystem --as lfs --module lfs`.

The new `pjforeign.json` project declaration records foreign dependencies.
Keep it with your project; `pjpm install` restores the runtime trees, while
`pjpm sync` verifies installed trees when their import metadata matches; a missing foreign cache requires an explicit `pjpm install` to avoid implicit build execution.
Foreign package files and the installed import index live under `.pjpm/foreign/`
and `.pjpm/foreign.json`. Payjar registry packages retain the existing
`.pjpm/packages/<name>/<version>` layout and native lockfile. Registry packages
with Python build metadata, npm package.json, or one Lua rockspec can also be
provisioned with a per-package runtime tree. Registry package authors can use
`[runtime].module` to specify the actual import name.

Example `main.pj` (the default binary target created by `pjpm init`):

```text
import "python:pygame" as pygame;
import lodash as ld;

public class main(@self) {
    pygame.init();
    let screen: Any = pygame.display.set_mode([800, 600]);
    pygame.display.set_caption("Payjar");
    let rect: Any = pygame.Rect(10, 20, 100, 50);
    rect.x = 30;
    println(rect.x);
    println(ld.chunk([1, 2, 3, 4], 2));
    pygame.quit();
}
```

Run from the project directory with `PJC run` (or `Payjar run` if the executable
has not been renamed), or `cargo run --manifest-path /path/to/Payjar/Cargo.toml -- run`.
When needed, set `PAYJAR_PJPM` to the absolute path to pjpm.py.

#### Runtime-qualified imports

A bare import retains existing local Payjar and built-in priority. For foreign
runtime imports, a locked registry package is selected from its exact lockfile
entry and bridge metadata; a declared foreign alias is selected from the
installed foreign index. If both claim the same bare alias, resolution fails
with an ambiguity diagnostic instead of selecting the registry implementation.
Registry metadata is never reinterpreted as a Python import.

Use quoted selectors to make the intended runtime explicit:

```text
import "python:pygame" as pygame;
import "rust:pygame" as native_game;
import "npm:lodash" as ld;
import "lua:lfs" as lfs;
```

`registry:NAME` selects a locked foreign-runtime registry package regardless of
its adapter; `rust:NAME` additionally requires native Rust. Ordinary Payjar
source libraries continue to use ordinary imports. Python, npm and Lua selectors
use installed foreign aliases, not registry aliases. For Python only, when no
matching managed alias exists, the selector imports from the selected Python
interpreter's environment. Undeclared environment packages are intentionally
not candidates for bare imports. Alternatively install with a distinct alias,
e.g. `pjpm add python:pygame --as py_game` and `import py_game;`.

Set `PAYJAR_PYTHON` to an absolute path to the Python executable in your virtual
environment (on Windows, its Scripts/python.exe). Otherwise Payjar uses
python3 on Unix or python on Windows via PATH. Install environment dependencies
with that same interpreter's `-m pip install pygame`. Managed workers retain
`-I -S` and use the explicit installation tree; environment Python workers use
`-I` and enable interpreter site initialization, including virtual-environment
site-packages, but ignore PYTHONPATH and user site-packages. They do not add
the current working directory. Native Rust stays on `-I -S` and its stable
`payjar_call_v1` ABI. These are separate workers; interpreter site packages and
site startup hooks execute trusted code, not sandboxed code.

Python standard library modules can also be imported directly (except when
a native module of the same name takes precedence):
```text
import urllib.parse as urls;
public class main(@self) {
    println(urls.urlparse("https://example.com").hostname);
}
```

### Runtimes and protocol

| Language | Runtime and package manager | Override executable |
| --- | --- | --- |
| Python | Python 3.11+ and pip | PAYJAR_PYTHON |
| JavaScript | Node.js 22+ and npm | PAYJAR_NODE |
| Lua | Lua 5.3/5.4 and LuaRocks; PJPM installs dkjson | PAYJAR_LUA |

Install the runtime/toolchain if `pjpm doctor` reports it missing. Lua
native rocks may also require the matching Lua development headers and a
C compiler. Native Python extensions require a compatible interpreter and
platform wheel or build tools. Keep PJPM and Payjar on the same Python executable.
No system-wide package installation is necessary.

The `foreign-runtime` Cargo feature (enabled by the default `native-cli` feature) is native-only. Restricted SDK engines, browser WASM and WASI cannot spawn these workers. The explicit `HostPackages` callback registry is a separate capability.

The Rust bridge uses one persistent worker per language and installation
tree, with request IDs, JSON lines, a 30-second request timeout, and child
process cleanup. Ordinary Python output and Node console output are redirected
to stderr; workers send protocol replies on stdout. Runtime exceptions become
Payjar runtime errors, which can be caught using `try { ... } except(e) { ... }`.

Primitives cross the wire by value. Integers are encoded as decimal strings to
preserve i64 precision. Foreign modules, functions, objects, lists, and maps
use remote references, preserving identity within the same worker. Payjar lists
and string-keyed maps are passed by value. Remote objects support attribute and
index access/assignment, method calls, length, and lazy iteration.
`typeOf` returns `foreign` for handles and `bool` for foreign booleans.
Foreign runtime values are represented by opaque handles. Dotted imports use the adapter's
submodule naming convention.

This is not a security sandbox: package installation and execution can run
third-party code with your account's permissions. Install packages you trust.
The current implementation does not automatically install system runtimes,
resolve versions across different foreign package managers, or provide
Python keyword arguments, arbitrary Payjar callbacks, cross-worker object
passing, or adapters for all other languages. Lua
uses zero-based Payjar indexing mapped to one-based Lua arrays; Lua methods
that require a self argument need that argument explicitly. Node supports
CommonJS and ES classes; ESM-only package resolution is limited. Python and native ABI handles are released after their last Payjar lease is
dropped and the next worker request is sent. JavaScript and Lua objects remain
in the worker's handle table until shutdown. All workers are shut down when
the interpreter environment ends.

To add a language, implement the RuntimeAdapter descriptor in
`src/payjar/runtime_bridge.rs`, supply a worker implementing the same
request operations, and extend PJPM's package-manager integration.
The evaluator does not need language-specific branches.

### Troubleshooting and tests

- Missing package: use `pjpm add` with the correct registry prefix and import
  alias; check `.pjpm/foreign.json`.
- Missing runtime: install the tool from the table above and set the
  corresponding override if it is not on PATH.
- Foreign exception: inspect the error's runtime and exception message.
- Test using `cargo fmt`, `cargo check`, `cargo test`,
  `python -m unittest discover -s tests -v`, and, after `cargo build`,
  `python tests/foreign_bridge_e2e.py`. The latter installs real third-party
  packages in a temporary project. Set `PAYJAR_TEST_LUA=1` when LuaRocks is
  available. The Foreign runtime bridge CI workflow runs these on Linux,
  Windows and macOS (Lua integration enabled on Linux).

---


## React IDE

The subdirectory `react-ide/` contains a browser‑based editor built with React and Monaco. To launch it:

```bash
cd react-ide
npm install
npm run dev
```

The IDE supports syntax highlighting and live execution via the PayJar interpreter.

See `react-ide/README.md` for more details.

---

## Changelog

See `CHANGELOG.md` for version history.

---

## License

PayJar is released under the MIT License. See `LICENSE` for full terms.
