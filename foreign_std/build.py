"""Explicitly build trusted standard-library adapters into a Payjar project."""
import argparse
import os
from pathlib import Path
import subprocess
import sys
import tempfile

SOURCE = Path(__file__).resolve().parent
LANGUAGES = ("c", "cpp", "rust", "go")


def build(project, languages):
    project = Path(project).resolve(strict=True)
    if not project.is_dir():
        raise ValueError("project must be a directory")
    filename = ("payjar_std.dll" if sys.platform == "win32" else
                "libpayjar_std" + (".dylib" if sys.platform == "darwin" else ".so"))
    shared = ["-dynamiclib"] if sys.platform == "darwin" else ["-shared"]
    pic = [] if os.name == "nt" else ["-fPIC"]
    for language in dict.fromkeys(languages):
        folder = project
        for part in ("foreign", language, "std"):
            folder = folder / part
            if folder.is_symlink():
                raise ValueError(f"refusing symlink directory: {folder}")
            folder.mkdir(exist_ok=True)
        target = folder / filename
        if target.is_symlink():
            raise ValueError(f"refusing symlink library: {target}")
        with tempfile.TemporaryDirectory(dir=folder) as temp:
            output = Path(temp) / filename
            env = dict(os.environ)
            if language == "c":
                cmd = [env.get("CC", "cc"), "-std=c11", "-O2", *shared, *pic,
                       str(SOURCE / "c/std.c"), "-o", str(output), "-lm"]
            elif language == "cpp":
                cmd = [env.get("CXX", "c++"), "-std=c++17", "-O2", *shared, *pic,
                       str(SOURCE / "cpp/std.cpp"), "-o", str(output)]
            elif language == "rust":
                cmd = [env.get("RUSTC", "rustc"), "--edition=2021", "--crate-type=cdylib",
                       "--crate-name=payjar_std", "-O", "-C", "panic=abort",
                       str(SOURCE / "rust/std.rs"), "-o", str(output)]
            elif language == "go":
                env["CGO_ENABLED"] = "1"
                cmd = [env.get("GO", "go"), "build", "-buildmode=c-shared",
                       "-o", str(output), str(SOURCE / "go/std.go")]
            else:
                raise ValueError(f"unsupported language: {language}")
            subprocess.run(cmd, check=True, env=env, timeout=300)
            os.replace(output, target)
        print(f"Built {language}: {target}")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--project", type=Path, default=Path.cwd())
    parser.add_argument("--languages", nargs="+", choices=LANGUAGES, default=LANGUAGES)
    args = parser.parse_args()
    try:
        build(args.project, args.languages)
    except (OSError, ValueError, subprocess.SubprocessError) as exc:
        parser.exit(1, f"foreign std build failed: {exc}\n")
