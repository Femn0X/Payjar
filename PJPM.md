# pjpm — Payjar Package Manager

`pjpm` is included in this repository as a Python 3.11+ CLI. It uses only the Python standard library; no pip install is required.

## Install / run

From a checkout of Payjar:

```sh
chmod +x pjpm
./pjpm --help
```

Or run directly with `python3 pjpm.py`. To make it available globally, copy `pjpm` and `pjpm.py` into a directory on your PATH. Windows users can run `py -3 pjpm.py`.

## Commands

- `pjpm init [name]` — create a project config.toml in the current directory.
- `pjpm create <name>` — create a project directory, config.toml and starter source.
- `pjpm add <name>[@constraint]` — add and install a registry dependency.
- `pjpm install` — explicitly synchronize config.toml dependencies and update pjpm.lock; legacy manifests remain readable.
- `pjpm sync` — install only missing/outdated configured dependencies, skip network when the local lock and cache are current.
- `pjpm remove <name>` / `uninstall <name>` — remove a dependency.
- `pjpm search <query>` or `search <name>@<constraint>` — discover packages and versions (for example `Geometry@1.0`).
- `pjpm info <name>[@constraint]`, `list` — inspect a specific release or list installed packages.
- `pjpm build [--approve-build]` — run the declared build adapter after confirmation.
- `pjpm run [args...]` — run the declared runtime entry point.
- `pjpm doctor` — show available language toolchains.
- `pjpm pack` — create a source archive and print its SHA-256 digest.

## Automatic dependencies from your project

Payjar now supports automatic installation of declared registry dependencies **before running a .pj program**. Add this section to your project's `config.toml`:

```toml
backend = "interpreter"

[dependencies]
Geometry = "1.0.1"
# Future v2 packages may use constraints such as ^1.2.0
```

Run `PJC run` in the configured project (use the built binary name `Payjar` if it is not installed as PJC). The interpreter runs `pjpm sync` in the project directory when the project declares dependencies in `pjpackage.toml` or `config.toml`. It prefers a local `./Geometry/init.pj` if present, otherwise installs the requested version under `.pjpm/packages/Geometry/1.0.1/`. When the lockfile and installed files match the declarations, `pjpm sync` skips network access. The package's exact version/source commit is recorded in `pjpm.lock`; commit the lockfile for reproducible projects, but not the downloaded `.pjpm/` directory.

Payjar finds the nearest ancestor directory containing `pjpackage.toml`, `package.toml`, or `config.toml`, then falls back to the current working directory. This lets you invoke a project's script from another folder without mixing its dependencies with the compiler's configuration. You can install without running code via `python3 /path/to/pjpm.py install` or `python3 /path/to/pjpm.py sync` from the project directory. The native executable embeds the matching PJPM client. Python 3.11+ is required; a separate PJPM installation is not. An explicit trusted absolute `PAYJAR_PJPM` override or `PAYJAR_PYTHON` interpreter override is supported. Project-local scripts are not automatically launched.

**Geometry note:** The original immutable `Geometry@1.0` package has malformed Payjar source. The companion [Geometry 1.0.1 registry PR](https://github.com/Femn0X/Payjar-Packages/pull/3) supplies an importable release without changing 1.0. Merge that registry PR before trying the example above.

**Import behavior:** Payjar libraries with a valid `[lib].path` or legacy `init.pj` can be imported directly. A Python, Rust, JavaScript, or other-language package can be downloaded and managed, but must expose a separately supported runtime bridge to be callable from Payjar; installing a package does **not** automatically transpile it.

**Safety:** Automatic installation only applies to declared project dependencies and their transitive dependencies; importing an undeclared package does not download it. Downloading/installing is non-executing; builds or custom package commands are not run automatically. Running imported Payjar source executes that code, so only use registries and packages you trust.

## Adding dependencies to a project

`pjpm add` records a dependency in the **current project's** `config.toml` (or its existing legacy v2 manifest). Running it from the Payjar compiler repository without a package manifest is not supported. Create or open a separate project first:

```sh
mkdir -p ~/payjar-demo
cd ~/payjar-demo
python3 ~/Payjar/pjpm.py init payjar-demo
python3 ~/Payjar/pjpm.py search Geometry@1.0
python3 ~/Payjar/pjpm.py add Geometry@1.0
python3 ~/Payjar/pjpm.py list
```

`search` can filter available versions by SemVer constraint; `info Geometry@1.0` displays that particular release. Legacy two-component versions like `1.0` remain supported as exact version strings.

## Universal manifest

```toml
[package]
schema = 2
name = "hello-python"
version = "1.0.0"
description = "Example"
kind = "executable"
language = "python"

[build]
adapter = "python"
args = ["-m", "compileall", "src"]

[runtime]
adapter = "python"
entry = "src/main.py"

[dependencies]
# Geometry = "1.0"
```

Adapters available out of the box: Python, Node.js, Payjar (`PJC`), Rust/Cargo, Go, Java/Gradle, and CMake. A package can use any language by declaring `adapter = "custom"` with a `command = ["program", "arg"]` array. Commands are argument vectors, never shell strings. Install does not execute package build scripts.

## Versioned registry and compatibility (pjpm 0.3)

The default registry is `https://github.com/Femn0X/Payjar-Packages`; set `PJPM_REGISTRY` to a different GitHub repository URL to override it.

The registry may publish a root `releases.json` index (schema 1) containing any number of package versions. Each entry has a **full immutable Git commit SHA** and a package path within that commit. `pjpm` reads and validates each pinned package manifest, selects a compatible version, resolves its transitive dependencies, and downloads the source from that fixed commit. The dependency resolver can backtrack when the newest release causes a constraint conflict. New v2 releases use SemVer; legacy releases such as `Geometry@1.0` keep their original version strings.

When a package does not have an index entry, `pjpm` falls back to its original root folder on the registry's `main` branch, supporting existing `pjpackage.toml`, `package.toml`, and `init.pj` layouts. Such **unindexed legacy sources are mutable**, unlike indexed releases.

```sh
pjpm add Geometry@1.0
pjpm install
pjpm info Geometry
pjpm update              # explicitly select newer compatible releases
```

`pjpm install` prefers versions and source commits already recorded in `pjpm.lock`. `pjpm update` selects the newest compatible releases instead. The lockfile stores the exact version, registry, source commit/path when indexed, and the SHA-256 digest of the downloaded source archive. Install verifies the saved digest, even when a copy of the package is already present. Cached packages live under `.pjpm/packages/<name>/<version>`; extraction is staged before replacing an installed version, and a `.pjpm-source.json` file records which archive produced it.

Supported constraints include exact versions, `^`, `~`, `>=`, `<=`, `>`, `<`, `!=`, and comma-separated ranges. `pjpm search` and `pjpm info` can discover indexed releases and root-format packages.

## Security and limitations

- Installing copies package source and **does not run package build scripts**. Builds require explicit approval (`--approve-build` is an explicit opt-in).
- Manifest commands use argument arrays rather than shell strings; **builds and runs are not sandboxed**.
- Source paths and ZIP extraction paths are validated. The installer rejects archives exceeding 20,000 entries or 512 MiB of declared uncompressed data. It still downloads the whole repository archive for each source commit; dedicated package archives are future work.
- Release entries must point to full commit SHAs, but release metadata is **not cryptographically signed** and is not currently audited against previous registry entries. GitHub repository permissions and review policies remain important.
- Publishing automation, signed provenance, a package-level artifact registry, a cross-language ABI, and WASI/native execution bridges are not implemented yet. Authoring packages in different languages does not imply transparent imports between those languages.

Run the unit tests with `python -m unittest discover -s tests -v`.

## Project workflow (0.4 development)

`pjpm create demo` creates a Payjar executable project containing `config.toml` and `main.pj`. `pjpm create Demo --kind library` creates a Payjar library with `init.pj`; library names must be Payjar identifiers. Use `--language python` or `--language javascript` for foreign-language starter projects. `pjpm init [name]` initializes a manifest in an existing directory and leaves source files alone unless `--scaffold` is specified. Existing project directories, manifests and source files are never silently overwritten. New projects default to Payjar rather than Python; existing manifests are unchanged.

`pjpm status [--json] [--check]` checks declared, local and locked dependencies without network or writes. `pjpm install --offline` and `pjpm sync --offline` verify the existing cache and lock without attempting installation or build scripts; they fail if synchronization is needed. Offline mode does not restore missing archives. No dependency build is permitted in offline mode. The bare command now shows help, and each subcommand has a description. Existing commands and the uninstall alias remain available.

### Dependency lifecycle

Adding/removing dependencies preserves unrelated pinned versions and archive digests when compatible, merges config.toml constraints, and resolves the remaining dependency graph before modifying metadata. Removing a direct requirement no longer deletes its cached package or removes a still-required transitive dependency. Cache cleanup is a separate future operation. Manifest edits are confined to a regular [dependencies] table and validated by re-parsing TOML; unsupported inline/dotted/multiline layouts fail without rewriting. Metadata files are replaced individually using temporary files, and a lock write failure restores the manifest. This is not a cross-file crash-atomic transaction or a concurrent-writer lock. Source cache changes from a failed install may remain but the manifest and lock stay unchanged. Add/remove may use the registry; offline status never does.

### Zero-command dependency setup

Declare dependencies once in the project manifest or config. Run the program normally with `import Package;`. Native Payjar automatically synchronizes the lock/cache before executing source, including nested project entry points, and follows imports inside installed Payjar packages. A complete matching cache avoids network access. No build scripts run automatically. The restricted SDKs retain host-supplied workspaces; this native CLI behavior does not grant filesystem or network access to embedded guests.

If a cached Payjar package's `init.pj` disappears, automatic synchronization restores it from the locked source archive instead of trusting the source marker alone. This is entry-presence validation, not a per-file integrity audit.

## Config-first project CLI (development)

New projects use `config.toml` only, with `[package]`, `[lib]`, `[bin]` or `[[bin]]`, `[dependencies]`, `[build]` and `[profile.dev/release]`. `PJC run [--bin NAME] [--release]` selects a configured executable, synchronizes dependencies and executes from the project root. `PJC check` parses configured sources and resolves imported packages without running guest code (not a full static type checker). `PJC init --bin/--lib`, `PJC new NAME --bin/--lib`, and `PJC cli` are supported. Direct file execution and autorun are no longer public CLI commands. Only the interpreter backend is supported; build emits portable source bundles, not native machine code. Optimizing release compilation is not implemented. Legacy package manifests remain readable. The config has priority when it declares [package].

Local Payjar libraries can be declared with `Library = { path = "../Library", version = "^1.0.0" }`. The name and optional version must match; nested local libraries and their registry requirements are discovered automatically. Local entries may use `[lib].path` rather than `init.pj`. Registry releases can use the new config manifest but cannot declare machine-local path dependencies. Portable export includes explicit local source libraries, mapping each configured library entry to its portable `Name/init.pj` alias; it rejects source collisions. Registry-to-local substitution in remote transitive graphs is not implemented.

### Project build, test and clean

`PJC build [--bin NAME] [--release]` synchronizes dependencies, checks executable targets/imports and produces SDK/IDE/WASI-compatible portable source bundles under `target/payjar/` (e.g. `release-app.workspace.json`). This is an interpreter source artifact, not native compilation or a standalone executable. A library-only project can use `pjpm pack`. `PJC check` also checks configured test files. `[[test]]` entries use `name` and `path` like binary targets; `PJC test [--test NAME]` runs those programs, with separate processes for all-tests mode and failure on nonzero exits. `PJC clean` removes only recognized generated workspace files from a marked output directory; it preserves dependencies, source and unrelated output. The native CLI can import its own configured library by `[lib].name`. Build snapshots contain project and dependency source; review before sharing.

Final boundary review: generated build directories reject symbolic links and Windows reparse points; their marker is created exclusively and checked before any cleanup. `clean` works even if a configured source has been removed. Target names are checked for case-insensitive collisions. Malformed TOML target/dependency table shapes report package errors rather than Python tracebacks. These checks cover pre-existing redirects, not a hostile concurrent filesystem writer. Explicit relative local dependency paths, including `../Library`, are an intentional trusted-project capability, not enabled by registry manifests.
