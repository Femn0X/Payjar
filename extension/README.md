# Payjar for Visual Studio Code

Official editor support maintained alongside the Rust Payjar runtime in the main repository.

## Features

- Official Payjar logo for the extension and `.pj` files (when the active file icon theme supports language icons).

- Syntax highlighting for `.pj` files, including asynchronous code, exceptions and complex numbers.
- Bracket matching, comments, auto-closing pairs, indentation and region folding.
- Run, check, build and test a Payjar project in the integrated terminal. Run/check/build/test actions are also available from the editor title when a `.pj` file is active.
- Starter snippets for entry points, classes, functions, conditionals, loops and exception handling.
- Run a named binary from `config.toml` or open the native REPL.

## Usage

### From source

Clone or update [Payjar](https://github.com/Femn0X/Payjar) and open its root folder in VS Code. With the Rust toolchain and native build prerequisites installed, run:

```sh
cargo build
```

The extension discovers the native executable in `target/debug/` or `target/release/` (the newest build wins). No PATH setup is needed in the source checkout. The default Cargo target directory is supported; if you use a custom target directory, configure the executable explicitly.

### Prebuilt CLI (no Rust toolchain)

Download the matching archive from [GitHub Releases](https://github.com/Femn0X/Payjar/releases) or the [Build Payjar workflow](https://github.com/Femn0X/Payjar/actions/workflows/build.yml). Windows x86-64/ARM64 and macOS universal builds are supported; Linux x86-64 tarballs are produced by current CI and included in future approved releases. Extract the archive, then put the executable on PATH or set **Payjar: Executable** to its absolute path in VS Code user settings (without arguments). Linux builds require compatible system libraries; on Unix make sure the binary is executable. Some project commands or foreign packages may also require Python or another language runtime.

Leave **Payjar: Executable** empty for automatic discovery: the local Cargo build in the trusted workspace, followed by `Payjar` or `PJC` on PATH. Any nonempty setting overrides discovery. The extension does not automatically download or run binaries from GitHub.

Open a trusted workspace containing a Payjar `config.toml`. Use the Command Palette and search for **Payjar:**, or click the Run Project action in a Payjar editor. The nearest project manifest inside the active workspace folder determines the working directory. Commands run against configured project targets, not arbitrary standalone files. Modified project files must be saved first. Compiler/check output appears in the task terminal; live diagnostics are not implemented.

The extension uses the locally built or installed native runtime and does not bundle or execute the older TypeScript interpreter. Syntax highlighting still works without the CLI and in restricted mode.

## Development

From this directory, with Node.js 20+:

```sh
npm ci
npm test
npx --yes @vscode/vsce@3 package --no-dependencies
```

Install the generated VSIX with the VS Code **Extensions: Install from VSIX** command. The package identity is `Femn0X.payjar-language`; uninstall any duplicate older Payjar extension if needed.

The former PayjarForVSC source remains available in its original repository for history. New development belongs here.
