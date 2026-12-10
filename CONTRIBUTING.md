# Contributing to Payjar

Thank you for your interest in Payjar! Contributions to the language, runtime bridges, tooling, examples and documentation are welcome.

## Start here

- Read the [README](README.md) and try the hello example.
- Browse [open issues](https://github.com/Femn0X/Payjar/issues) before starting work to avoid duplicates.
- For substantial changes to syntax, runtime compatibility or public APIs, open an issue first to discuss the design.

## Development setup

Install Git, Rust (including Cargo), and Python 3.11+. Install Node.js/npm if working on the IDE or extension, and the relevant runtime if developing a foreign-language integration.

```bash
git clone https://github.com/Femn0X/Payjar.git
cd Payjar
cargo build
```

On Linux/macOS, run the bundled example with `./target/debug/Payjar run --bin hello`. On Windows, use `target\\debug\\Payjar.exe`.

## Checks before submitting

Run the checks relevant to your changes:

```bash
cargo fmt --check
cargo check
cargo test
python -m unittest discover -s tests -v
```

For changes to foreign-language bridges, see the [README's troubleshooting and tests section](README.md#troubleshooting-and-tests) for additional integration tests and runtime requirements. For changes to the IDE or extension, follow their respective [Studio](react-ide/README.md) and [extension](extension/README.md) guides.

Only install and execute dependencies you trust. Foreign runtime integrations are not a security sandbox.

## What makes a useful pull request?

1. Fork the repository or create a branch.
2. Keep changes focused on a single problem.
3. Add or update tests, examples and documentation when behavior changes.
4. Describe the motivation, implementation, tests run and known limitations in the pull request.
5. Link related issues, if any.

Documentation improvements, small reproducible examples and helpful bug reports are just as valuable as new features.

## Reporting problems

Include the Payjar version or commit, operating system, relevant runtime versions, minimal reproduction, expected behavior and actual output. Remove secrets and personal information from logs and examples.

By contributing, you agree that your contributions are licensed under the project's [MIT license](LICENSE).
