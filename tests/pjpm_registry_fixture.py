"""Local deterministic registry fixture for the native executable test."""
import io
import sys
import zipfile
from pathlib import Path
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import pjpm

def metadata(name):
    dependencies = {"Helper": "1.0.0"} if name == "Demo" else {}
    return {"name": name, "version": "1.0.0", "commit": "a" * 40,
            "path": name, "language": "payjar", "dependencies": dependencies}

def archive():
    stream = io.BytesIO()
    with zipfile.ZipFile(stream, "w") as out:
        for name, source in (
            ("Demo", "package Demo; import Helper; func answer() -> Int { return helper(); }"),
            ("Helper", "package Helper; func helper() -> Int { return 42; }"),
        ):
            manifest = f'[package]\nschema=2\nname="{name}"\nversion="1.0.0"\nlanguage="payjar"\n'
            if name == "Demo":
                manifest += '[dependencies]\nHelper="1.0.0"\n'
            out.writestr(zipfile.ZipInfo(f"registry/{name}/pjpackage.toml"), manifest)
            out.writestr(zipfile.ZipInfo(f"registry/{name}/init.pj"), source)
    return stream.getvalue()

with patch.object(pjpm, "registry_candidates", side_effect=lambda name: [metadata(name)]), \
     patch.object(pjpm, "read_registry_manifest", side_effect=lambda name, ref, path: metadata(name)), \
     patch.object(pjpm, "http", return_value=archive()):
    raise SystemExit(pjpm.main())
