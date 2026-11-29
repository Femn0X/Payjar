"""Stage a trusted local native build into a platform-specific wheel."""
import argparse
import pathlib
import shutil
import subprocess
import sys
import tempfile
import zipfile

ROOT = pathlib.Path(__file__).resolve().parent

def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("library", type=pathlib.Path)
    parser.add_argument("--out", type=pathlib.Path, required=True)
    args = parser.parse_args()
    expected = {"win32":"payjar_c.dll", "darwin":"libpayjar_c.dylib"}.get(sys.platform)
    if expected is None and sys.platform.startswith("linux"):
        expected = "libpayjar_c.so"
    library = args.library.resolve(strict=True)
    if expected is None or library.name != expected or not library.is_file():
        parser.error("library must be the current platform's Payjar shared library")
    output = args.out.resolve()
    output.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory() as temp:
        stage = pathlib.Path(temp) / "python"
        shutil.copytree(ROOT, stage, ignore=shutil.ignore_patterns(
            "_native", "target", "dist", "build", "*.egg-info", "__pycache__", ".venv"
        ))
        native = stage / "src/payjar/_native"
        native.mkdir()
        shutil.copyfile(library, native / expected)
        wheels = pathlib.Path(temp) / "wheels"
        subprocess.run([sys.executable, "-m", "pip", "wheel", "--no-deps",
                        "--wheel-dir", str(wheels), str(stage)], check=True)
        built = list(wheels.glob("*.whl"))
        if len(built) != 1 or built[0].name.endswith("-any.whl"):
            raise RuntimeError("expected exactly one platform wheel")
        with zipfile.ZipFile(built[0]) as archive:
            if "payjar/_native/" + expected not in archive.namelist():
                raise RuntimeError("native library missing from wheel")
        dest = output / built[0].name
        shutil.copyfile(built[0], dest)
        print(dest)

if __name__ == "__main__":
    main()
