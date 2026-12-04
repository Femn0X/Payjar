"""Offline regression for the Rust ABI worker (requires rustc)."""
import json
import pathlib
import shutil
import subprocess
import sys
import tempfile
import unittest

ROOT = pathlib.Path(__file__).resolve().parents[1]
WORKER = ROOT / "src/payjar/bridge/python.py"

@unittest.skipUnless(shutil.which("rustc"), "rustc required")
class NativeBridgeTest(unittest.TestCase):
    def test_import_and_call(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = pathlib.Path(tmp)
            src = root / "fixture.rs"
            src.write_text("""
use std::ffi::c_void;
#[no_mangle]
pub unsafe extern "C" fn payjar_call_v1(
    data: *const u8, len: usize,
    reply: unsafe extern "C" fn(*mut c_void, *const u8, usize),
    ctx: *mut c_void,
) -> i32 {
    let request = std::str::from_utf8(std::slice::from_raw_parts(data, len)).unwrap();
    let result: &[u8] = if request.contains("answer") { b"42" } else { b"null" };
    reply(ctx, result.as_ptr(), result.len());
    0
}
""", encoding="utf-8")
            name = ("fixture.dll" if sys.platform == "win32" else
                    "libfixture.dylib" if sys.platform == "darwin" else "libfixture.so")
            subprocess.run(["rustc", "--crate-type", "cdylib", str(src), "-o", str(root / name)], check=True)
            queries = [
                {"id": 1, "op": "import", "module": "fixture", "stdlib": False},
                {"id": 2, "op": "member_call", "object": 1, "name": "answer", "args": []},
                {"id": 3, "op": "import", "module": "fixture", "stdlib": False},
                {"op": "shutdown"},
            ]
            result = subprocess.run([sys.executable, "-I", "-S", str(WORKER), str(root), "--native-rust"],
                                    input="".join(json.dumps(q) + "\n" for q in queries),
                                    text=True, capture_output=True, check=True, timeout=30)
            replies = [json.loads(line.removeprefix("PJBRIDGE ")) for line in result.stdout.splitlines()]
            self.assertEqual(replies, [{"id": 1, "result": {"ref": 1}},
                                       {"id": 2, "result": {"int": "42"}},
                                       {"id": 3, "result": {"ref": 1}}])

if __name__ == "__main__":
    unittest.main()
