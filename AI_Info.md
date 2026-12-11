# AI Usage Policy

AI tools are welcome as assistants when contributing to Payjar. They are here to help developers, not replace their judgment, understanding or responsibility.

**AI-assisted development is allowed. Vibe coding is not.**

This policy applies to code, tests, documentation and other contributions, regardless of which AI tool or model is used.

## 1. Acceptable use

You may use AI tools to:

- Understand existing code, architecture and unfamiliar concepts.
- Brainstorm approaches and compare implementation options.
- Help diagnose bugs, interpret errors and review changes.
- Suggest focused code improvements, tests or documentation.
- Assist with repetitive work that you can independently review and verify.

AI-generated suggestions are not automatically correct. Check them against the actual repository and adapt them where necessary.

## 2. Unacceptable use

Do not:

- Submit AI-generated changes you do not understand or cannot explain.
- Use trial-and-error prompting as a substitute for understanding the problem (often called vibe coding).
- Generate large, unrelated rewrites or unnecessary features without prior discussion.
- Invent Payjar syntax, APIs, dependencies, test results or supported platforms.
- Hide known errors, remove meaningful tests or weaken security checks just to make a change pass.
- Share secrets, credentials, signing keys, private data or other sensitive information with AI services.

The contributor, not the AI tool, is responsible for every submitted change, including its correctness, security and compliance with the project's [MIT license](LICENSE).

## 3. Branch naming

Use descriptive branch names that explain the purpose of the change, for example:

- `fix/parser-error`
- `feat/language-feature`
- `docs/update-examples`
- `test/runtime-regression`

The maintainer occasionally uses `codex/...` branch names as a joke. These names are reserved for the maintainer and contributors explicitly trusted by the maintainer. If you have not been given permission, do not use them. Using Codex or another AI assistant does not grant that permission.

## 4. Guidance for AI coding assistants

Payjar is an experimental programming language with a Rust-based interpreter, native and portable SDKs, foreign-language bridges, a package manager and editor tooling. It is not Java or JavaScript, even though its syntax resembles them.

Before suggesting or making changes, read [CONTRIBUTING.md](CONTRIBUTING.md), the relevant sections of [README.md](README.md) and the existing implementation and tests. Do not rely on assumptions about how Payjar works.

### Repository map

| Area | Where to look |
| --- | --- |
| Lexer, parser and AST | `src/payjar/lexer.rs`, `parser.rs` and `ast.rs` in the same directory |
| Interpreter and built-ins | [src/payjar/evaluator.rs](src/payjar/evaluator.rs), [src/payjar/builtins/](src/payjar/builtins/) |
| CLI and project handling | [src/main.rs](src/main.rs), [src/project_cli.rs](src/project_cli.rs), [src/payjar/workspace.rs](src/payjar/workspace.rs) |
| Assembly backend | [ASSEMBLY_BACKEND.md](ASSEMBLY_BACKEND.md), `src/payjar/asm*.rs` |
| Package manager (PJPM) | [pjpm.py](pjpm.py), [PJPM.md](PJPM.md), [src/payjar/package_manager.rs](src/payjar/package_manager.rs) |
| SDK and interoperability | [src/payjar/sdk.rs](src/payjar/sdk.rs), [src/payjar/runtime_bridge.rs](src/payjar/runtime_bridge.rs), [bindings/](bindings/), [SDK architecture](docs/SDK_ARCHITECTURE.md) |
| Payjar Studio | [react-ide/](react-ide/), [Studio guide](react-ide/README.md) |
| VS Code extension | [extension/](extension/), [extension guide](extension/README.md) |
| Examples and tests | [examples/](examples/), [tests/](tests/) |
| CI and releases | [.github/workflows/](.github/workflows/), [release checklist](docs/RELEASE_CHECKLIST.md) |

### Development expectations

- Keep changes small, focused and consistent with existing conventions. Do not rewrite unrelated files.
- Preserve existing language semantics and public APIs unless a breaking change has been discussed.
- For syntax or runtime changes, consider the lexer, parser, AST, evaluator, applicable backends, tests, examples and editor syntax support together.
- Respect Rust feature flags and target-specific dependencies in [Cargo.toml](Cargo.toml). Do not assume native functionality is available in WASM or WASI, or that all backends support the same language features.
- Foreign-language integrations are experimental and are not security sandboxes. Preserve trust boundaries and document limitations rather than promising unsupported functionality.
- Avoid modifying generated bundles, compiled binaries, release artifacts or unrelated dependency lockfiles unless the task specifically requires it.
- Do not publish releases, bypass review gates or perform unrelated repository actions on your own initiative.
- When requirements are unclear, state assumptions. For substantial design changes, follow the issue-first process in [CONTRIBUTING.md](CONTRIBUTING.md).

## 5. Testing and verification

Run the checks relevant to your contribution. The standard checks documented in [CONTRIBUTING.md](CONTRIBUTING.md) are:

```bash
cargo fmt --check
cargo check
cargo test
python -m unittest discover -s tests -v
```

For changes affecting the portable Rust core, also consider:

```bash
cargo check --no-default-features --lib
```

For PJPM, SDKs, bridges, Payjar Studio and the VS Code extension, consult the relevant component documentation and [CI workflows](.github/workflows/) for the appropriate platform-specific checks and prerequisites.

Add regression tests for bug fixes and tests for new behavior where appropriate. Update examples and documentation when behavior changes.

Never claim that a build or test passed unless it was actually executed and passed. Clearly report failed, skipped or unavailable checks, including any limitations of the environment.

## 6. Pull requests

Before opening a pull request, review the complete diff yourself and make sure you can explain what changed, why it changed and how it was verified.

For substantial AI-assisted changes, briefly describe how AI was used in the pull request. Routine autocomplete and minor wording suggestions do not need a detailed disclosure.

A useful pull request includes:

- The problem or motivation.
- A summary of the implementation.
- Relevant tests and their actual results.
- Known limitations or compatibility concerns.
- A short AI assistance disclosure, where applicable.

The maintainer may ask for clarification or changes, or decline contributions that do not meet these expectations.

---

**Use AI to support your work, not to replace your understanding of it.**

For general contribution rules, see [CONTRIBUTING.md](CONTRIBUTING.md).
