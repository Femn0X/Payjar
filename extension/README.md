# Payjar for Visual Studio Code

Official editor support maintained alongside the Rust Payjar runtime in the main repository.

## Features

- Syntax highlighting for `.pj` files, including asynchronous code, exceptions and complex numbers.
- Bracket matching, comments, auto-closing pairs, indentation and region folding.
- Run, check, build and test a Payjar project in the integrated terminal.
- Run a named binary from `config.toml` or open the native REPL.

## Usage

Install the native Payjar CLI and add it to PATH. If you installed it as `PJC`, set **Payjar: Executable** to `PJC` in your user settings. You can also use an absolute executable path, without extra arguments.

Open a trusted workspace containing a Payjar `config.toml`. Use the Command Palette and search for **Payjar:**, or click the Run Project action in a Payjar editor. The nearest project manifest inside the active workspace folder determines the working directory. Commands run against configured project targets, not arbitrary standalone files. Modified project files must be saved first. Compiler/check output appears in the task terminal; live diagnostics are not implemented.

The extension uses the installed native runtime and does not bundle or execute the older TypeScript interpreter. Syntax highlighting still works without the CLI and in restricted mode.

## Development

From this directory, with Node.js 20+:

```sh
npm ci
npm test
npx --yes @vscode/vsce@3 package --no-dependencies
```

Install the generated VSIX with the VS Code **Extensions: Install from VSIX** command. The package identity is `Femn0X.payjar-language`; uninstall any duplicate older Payjar extension if needed.

The former PayjarForVSC source remains available in its original repository for history. New development belongs here.
