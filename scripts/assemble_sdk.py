"""Assemble tested same-commit GitHub Actions SDK artifacts; never publish."""
from __future__ import annotations

import argparse
import hashlib
import json
import os
import re
import shutil
import subprocess
import tempfile
import zipfile
from pathlib import Path

ARTIFACTS = {
    "sdk-native-bindings.yml": (
        "payjar-c-linux", "payjar-c-ubuntu-latest", "payjar-c-macos-latest",
        "payjar-c-windows-latest", "payjar-python-ubuntu-latest",
        "payjar-python-macos-latest", "payjar-python-windows-latest",
    ),
    "sdk-wasm.yml": ("experimental-payjar-npm", "experimental-payjar-wasm"),
    "sdk-wasi.yml": ("experimental-payjar-wasi",),
    "react-ide.yml": ("payjar-studio-browser",),
}
EXPECTED = {name for names in ARTIFACTS.values() for name in names}
ROOT = Path(__file__).resolve().parents[1]


def digest(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def validate_artifact(name, files):
    if not files:
        raise ValueError(f"{name}: artifact is empty")
    basenames = {file.name for file in files}
    if name.startswith("payjar-python-"):
        wheels = [file for file in files if file.suffix == ".whl"]
        if len(wheels) != 1 or wheels[0].name.endswith("-any.whl"):
            raise ValueError(f"{name}: expected one platform wheel")
    elif name.startswith("payjar-c-"):
        library = ("payjar_c.dll" if "windows" in name else
                   "libpayjar_c.dylib" if "macos" in name else "libpayjar_c.so")
        required = {library, "payjar.h"}
        if name == "payjar-c-linux":
            required.add("libpayjar_c.a")
        if not required <= basenames:
            raise ValueError(f"{name}: missing native library or header")
    elif name == "experimental-payjar-npm":
        if len([file for file in files if file.suffix == ".tgz"]) != 1:
            raise ValueError("expected exactly one npm tarball")
    elif name == "experimental-payjar-wasi":
        if "payjar-wasi.wasm" not in basenames:
            raise ValueError("missing WASI executable")
    elif name == "experimental-payjar-wasm":
        if sum(file.name == "payjar_wasm_bg.wasm" for file in files) < 2:
            raise ValueError("missing browser or Node wasm")
    elif name == "payjar-studio-browser":
        if "index.html" not in basenames or not any(file.suffix == ".wasm" for file in files):
            raise ValueError("missing compiled Studio or WASM asset")


def assemble(staging, output, provenance, license_file=ROOT / "LICENSE"):
    staging, output = Path(staging), Path(output)
    if {path.name for path in staging.iterdir()} != EXPECTED:
        raise ValueError("SDK artifact set is incomplete or unexpected")
    sources = []
    for name in sorted(EXPECTED):
        folder = staging / name
        if not folder.is_dir() or folder.is_symlink():
            raise ValueError(f"{name}: invalid artifact directory")
        files = []
        for path in sorted(folder.rglob("*")):
            if path.is_symlink():
                raise ValueError(f"{name}: unexpected symbolic link")
            if path.is_file():
                files.append(path)
        validate_artifact(name, files)
        sources.extend((path.relative_to(staging).as_posix(), path) for path in files)
    sources.append(("LICENSE", Path(license_file)))
    entries = [{"path": name, "bytes": path.stat().st_size, "sha256": digest(path)}
               for name, path in sources]
    output.mkdir(parents=True, exist_ok=True)
    return write_distribution(output, sources, provenance, entries)


def write_distribution(output, sources, provenance, entries):
    bundle = output / "payjar-sdk.zip"
    checksums = output / "SHA256SUMS"
    created = []
    try:
        # Exclusive creation preserves any existing distribution. Track
        # only files owned by this invocation so failures can be retried.
        with bundle.open("xb") as target:
            created.append(bundle)
            with zipfile.ZipFile(target, "w", compression=zipfile.ZIP_DEFLATED) as archive:
                for name, path in sources:
                    archive.write(path, name)
                archive.writestr("manifest.json", json.dumps({
                    **provenance, "schema": 1, "files": entries,
                }, indent=2) + "\n")
        with checksums.open("x", encoding="ascii") as stream:
            created.append(checksums)
            stream.write(f"{digest(bundle)}  {bundle.name}\n")
    except BaseException:
        for path in reversed(created):
            path.unlink()
        raise
    return bundle


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("verified_runs", type=Path)
    parser.add_argument("--out", type=Path, required=True)
    args = parser.parse_args()
    provenance = json.loads(args.verified_runs.read_text(encoding="utf-8"))
    repository = provenance["repository"]
    commit = provenance["commit"]
    if (repository != os.environ["GITHUB_REPOSITORY"] or commit != os.environ["GITHUB_SHA"]
            or not re.fullmatch(r"[0-9a-f]{40}", commit)):
        parser.error("verified run manifest does not match this workflow commit")
    with tempfile.TemporaryDirectory() as temp:
        staging = Path(temp)
        for workflow, names in ARTIFACTS.items():
            run = provenance["runs"][workflow]
            if type(run) is not int or run <= 0:
                parser.error("invalid verified workflow run ID")
            for name in names:
                subprocess.run(["gh", "run", "download", str(run), "--repo", repository,
                                "--name", name, "--dir", str(staging / name)],
                               check=True, timeout=300)
        print(assemble(staging, args.out, provenance))


if __name__ == "__main__":
    main()
