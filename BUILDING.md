# Building Payjar

Payjar uses Rust (edition 2024), with separate workflows for the native runtime,
WebAssembly SDK, browser IDE, Android app, and VS Code extension. Build artifacts
are produced by GitHub Actions so each platform is compiled on its native runner.

## Native CLI

Install the stable Rust toolchain and the platform's native build prerequisites.

```sh
cargo build --release
cargo test --all-targets
```

The native build workflow produces:

- Linux x86_64 tarball
- Windows x86_64 and ARM64 ZIP archives
- macOS universal (Apple Silicon + Intel) ZIP archive
- Assembly ABI smoke tests for x86, x86_64, ARM, AArch64 and RISC-V 64

See `.github/workflows/build.yml`. Pushes and pull requests run the build/test
matrix; release publication is a separate, manually dispatched and gated step.

## Browser IDE and WebAssembly runtime

The React IDE deliberately uses the Rust WebAssembly runtime; it has no fallback
interpreter. From the repository root:

```sh
rustup toolchain install nightly --component rust-src --target wasm32-unknown-unknown
cargo install wasm-bindgen-cli --version 0.2.129 --locked
RUSTFLAGS='-Cpanic=unwind -Cllvm-args=-wasm-use-legacy-eh=false' \
  cargo +nightly build -Zbuild-std=std,panic_unwind \
  --manifest-path bindings/wasm/Cargo.toml \
  --target wasm32-unknown-unknown --release
wasm-bindgen --target web --out-dir bindings/wasm/pkg-web \
  bindings/wasm/target/wasm32-unknown-unknown/release/payjar_wasm.wasm
wasm-bindgen --target nodejs --out-dir bindings/wasm/pkg-node \
  bindings/wasm/target/wasm32-unknown-unknown/release/payjar_wasm.wasm
node bindings/wasm/build-npm.mjs
cd react-ide
npm ci
npm run build
```

The React IDE workflow also runs the production build in Chromium and uploads
the browser distribution as an artifact. Monaco Editor and its workers are
bundled locally; no CDN is needed to initialize the editor.

## Android

The Android workflow builds the web assets, syncs Capacitor, and produces an
unsigned release AAB:

```sh
cd react-ide
npm ci
npm run build
npx cap sync android
cd android
./gradlew bundleRelease
```

GitHub Actions uploads the unsigned bundle. Signing is a separate manual
workflow dispatch and requires the repository's Android upload-key secrets
and the protected `android-release` environment. Never commit signing keys.

## VS Code extension

```sh
cd extension
npm ci
npm run check
npx --yes @vscode/vsce@3 package --no-dependencies
```

The extension workflow tests on Linux, Windows and macOS, then packages a
platform-independent VSIX. The extension includes `.pj` syntax highlighting,
project commands, and starter snippets. Native execution requires a trusted
workspace and a locally installed or built Payjar CLI; the extension does not
download or execute a binary automatically.

## Other validation workflows

- `.github/workflows/sdk-native-bindings.yml`: native C/Python SDK tests
- `.github/workflows/sdk-portability.yml`: headless Rust SDK and WebAssembly compile checks
- `.github/workflows/sdk-wasi.yml`: experimental WASI build and smoke tests
- `.github/workflows/foreign-bridge.yml`: language bridge integration tests
- `.github/workflows/pjpm.yml`: package-manager tests and native autosync checks
- `.github/workflows/security.yml`: dependency and repository security checks

The CI workflows are the source of truth for supported targets and release
artifacts. Check the Actions tab for the exact result and artifact list for a
specific commit.
