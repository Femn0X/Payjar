# Payjar SDK release readiness

This draft branch is **not approved for merge or publication**. Build/test success
is necessary but not sufficient. The current SDKs are for trusted code; they do
not constitute a general security sandbox.

## Before merge

- All required CI jobs succeed on the exact final PR commit, including the native
  CLI, all five assembly targets, three-platform Rust/Python SDK tests, C client,
  WASI execution, Node/browser WASM execution, TypeScript consumer, package
  manager, production IDE tests and the real-package foreign-runtime matrix.
- Review CodeQL and RustSec Cargo Audit findings individually, as well as any
  outstanding findings from earlier Perch scans. Fix reproducible defects and
  record dispositions for compatibility requirements or false positives. Do not
  disable scanning or mark an unreviewed warning as resolved.
- Review the FFI caller contract, host callback privileges, native CLI shell,
  environment mutation and networking, and residual resource exhaustion risk.
- Document supported platforms and package adapters accurately; no automatic
  universal foreign-language support or untrusted guest isolation is claimed. The
  native CLI has experimental Python, Node.js and Lua package adapters; restricted
  SDK and WebAssembly execution do not launch foreign runtimes.
- Review and approve the complete PR diff.

## Before release

- Merge only after approval. Re-run each required workflow on the exact main
  commit. Use workflow dispatch on main for path-filtered workflows if needed.
- Require a successful `security.yml` run on the exact main commit. CodeQL scans
  Rust, Python and JavaScript/TypeScript; Cargo Audit checks Rust dependency
  resolutions. A successful CodeQL run means analysis completed, not that there
  are no findings. Review the repository's Code scanning alerts and Cargo Audit
  warnings before approving release; resolve or document findings. Cargo Audit
  fails on known vulnerabilities. Because Cargo.lock files are not tracked,
  this audits CI-generated dependency resolutions, not necessarily every build's
  exact dependency set. Tracking lockfiles and using locked builds is recommended.
  No paid Perch scan is required. If the repository separately requires the
  old Perch status in branch protection, replace that required status with the
  new security jobs after they are configured and passing. Keep review and other
  required checks in place.
- Review version consistency, license and SDK package metadata. Build and verify
  fresh artifacts, checksums and installation instructions; platform Python wheels are built/tested in CI; Rust crate publication, npm/PyPI publication and mobile/Tauri builds remain separate.
- Protect the GitHub Actions `release` environment with required reviewers in
  repository settings (the workflow cannot itself configure those reviewers).
- Create a version tag matching Cargo.toml only after the above checks.
- Tags no longer automatically publish. To create a native CLI draft release,
  explicitly dispatch Build Payjar on the version tag with publish_release=true.
  The workflow checks main ancestry, tag/version and all required successful
  main CI runs plus the free security workflow on the exact commit before invoking
  the release action.
  The resulting release is a draft and still requires manual review/publication.
- The gated draft release collects the tested same-commit C libraries and headers, Python platform wheels, npm tarball, WASM bindings, WASI executable and Studio build into payjar-sdk.zip with an embedded per-file SHA-256 manifest and a bundle checksum. No registry upload is enabled. Rust consumers can use the source checkout; no crates.io package is published.

If a required check is missing, pending or failed, the gate blocks the release.
No release tags, GitHub Releases or registry packages were created by this PR.

## Scope boundary

PJC command-line redesign and PJPM UX/registry redesign are deferred to separate follow-up PRs. This SDK PR retains their existing behavior except for the additive portable workspace export and release safeguards already documented. Do not equate passing integration tests with an independent security audit.

A focused security pass addressed C callback reentry/free, host bridge text amplification, and native HTTP header bounds. Remaining risks include caller-supplied FFI memory validity, legacy MD5 compatibility, native process-wide environment mutation, trusted CLI network/shell/filesystem capabilities, package cache integrity and incomplete resource isolation. Perch findings remain open pending disposition; this is not an independent security audit.
