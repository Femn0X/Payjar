import json
import tempfile
import unittest
import zipfile
from pathlib import Path

from scripts.assemble_sdk import ARTIFACTS, assemble, digest


class SdkDistributionTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name)
        self.staging = self.root / "staging"
        self.out = self.root / "out"
        for names in ARTIFACTS.values():
            for name in names:
                folder = self.staging / name
                folder.mkdir(parents=True)
                files = []
                if name.startswith("payjar-python-"):
                    files = ["payjar-1.5.0-py3-none-testplatform.whl"]
                elif name.startswith("payjar-c-"):
                    lib = "payjar_c.dll" if "windows" in name else "libpayjar_c.dylib" if "macos" in name else "libpayjar_c.so"
                    files = ["include/payjar.h", lib]
                    if name == "payjar-c-linux":
                        files += ["libpayjar_c.a"]
                elif name == "experimental-payjar-npm":
                    files = ["payjar-sdk.tgz"]
                elif name == "experimental-payjar-wasi":
                    files = ["payjar-wasi.wasm"]
                elif name == "experimental-payjar-wasm":
                    files = ["pkg-node/payjar_wasm_bg.wasm", "pkg-web/payjar_wasm_bg.wasm"]
                elif name == "payjar-studio-browser":
                    files = ["index.html", "assets/runtime.wasm"]
                for filename in files:
                    file = folder / filename
                    file.parent.mkdir(parents=True, exist_ok=True)
                    file.write_bytes(filename.encode())
        self.provenance = {"repository": "example/payjar", "commit": "a"*40, "runs": {}}

    def test_archive_has_manifest_and_checksum(self):
        result = assemble(self.staging, self.out, self.provenance)
        with zipfile.ZipFile(result) as archive:
            manifest = json.loads(archive.read("manifest.json"))
            self.assertEqual(manifest["commit"], self.provenance["commit"])
            for entry in manifest["files"]:
                import hashlib
                self.assertEqual(hashlib.sha256(archive.read(entry["path"])).hexdigest(), entry["sha256"])
        self.assertEqual((self.out / "SHA256SUMS").read_text(), f"{digest(result)}  payjar-sdk.zip\n")

    def test_missing_and_pure_wheel_rejected(self):
        wheel = next((self.staging / "payjar-python-ubuntu-latest").glob("*.whl"))
        wheel.rename(wheel.with_name("payjar-1.5.0-py3-none-any.whl"))
        with self.assertRaisesRegex(ValueError, "platform wheel"):
            assemble(self.staging, self.out, self.provenance)
        self.assertFalse((self.out / "payjar-sdk.zip").exists())

    def test_existing_checksum_preserved_and_partial_archive_removed(self):
        self.out.mkdir()
        checksum = self.out / "SHA256SUMS"
        checksum.write_text("existing checksum", encoding="ascii")
        with self.assertRaises(FileExistsError):
            assemble(self.staging, self.out, self.provenance)
        self.assertEqual(checksum.read_text(encoding="ascii"), "existing checksum")
        self.assertFalse((self.out / "payjar-sdk.zip").exists())
        checksum.unlink()
        self.assertTrue(assemble(self.staging, self.out, self.provenance).is_file())

    def test_existing_archive_preserved(self):
        self.out.mkdir()
        bundle = self.out / "payjar-sdk.zip"
        bundle.write_bytes(b"existing archive")
        with self.assertRaises(FileExistsError):
            assemble(self.staging, self.out, self.provenance)
        self.assertEqual(bundle.read_bytes(), b"existing archive")
        self.assertFalse((self.out / "SHA256SUMS").exists())
