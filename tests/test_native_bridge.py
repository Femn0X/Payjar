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
    let (result, status): (&[u8], i32) = if request.contains("answer") {
        (b"42", 0)
    } else if request.contains("args_check") && request.contains("[7, \\"text\\"]") {
        (b"[7, \\"text\\"]", 0)
    } else if request.contains("double_reply") {
        reply(ctx, b"1".as_ptr(), 1);
        reply(ctx, b"2".as_ptr(), 1);
        return 0;
    } else if request.contains("missing_reply") {
        return 0;
    } else if request.contains("nonfinite") {
        (b"NaN", 0)
    } else {
        (b"\\"unknown method\\"", 1)
    };
    reply(ctx, result.as_ptr(), result.len());
    status
}
""", encoding="utf-8")
            name = ("fixture.dll" if sys.platform == "win32" else
                    "libfixture.dylib" if sys.platform == "darwin" else "libfixture.so")
            subprocess.run(["rustc", "--crate-type", "cdylib", str(src), "-o", str(root / name)], check=True)
            queries = [
                {"id": 1, "op": "import", "module": "fixture", "stdlib": False},
                {"id": 2, "op": "member_call", "object": 1, "name": "answer", "args": []},
                {"id": 3, "op": "import", "module": "fixture", "stdlib": False},
                {"id": 4, "op": "member_call", "object": 1, "name": "args_check",
                 "args": [{"int": "7"}, "text"]},
                {"id": 5, "op": "index", "object": 2, "key": {"int": "1"}},
                {"id": 6, "op": "member_call", "object": 1, "name": "unknown", "args": []},
                {"id": 7, "op": "member_call", "object": 1, "name": "double_reply", "args": []},
                {"id": 8, "op": "member_call", "object": 1, "name": "missing_reply", "args": []},
                {"id": 9, "op": "member_call", "object": 1, "name": "nonfinite", "args": []},
                {"id": 10, "op": "import", "module": "missing_fixture"},
                {"op": "shutdown"},
            ]
            result = subprocess.run([sys.executable, "-I", "-S", str(WORKER), str(root), "--native-rust"],
                                    input="".join(json.dumps(q) + "\n" for q in queries),
                                    text=True, capture_output=True, check=True, timeout=30)
            replies = [json.loads(line.removeprefix("PJBRIDGE ")) for line in result.stdout.splitlines()]
            self.assertEqual(replies[:5], [{"id": 1, "result": {"ref": 1}},
                                       {"id": 2, "result": {"int": "42"}},
                                       {"id": 3, "result": {"ref": 1}},
                                       {"id": 4, "result": {"ref": 2}},
                                       {"id": 5, "result": "text"}])
            self.assertIn("RuntimeError: unknown method", replies[5]["error"])
            self.assertIn("exactly one valid reply", replies[6]["error"])
            self.assertIn("exactly one valid reply", replies[7]["error"])
            self.assertIn("invalid native JSON constant", replies[8]["error"])
            self.assertIn("missing or unsafe native library", replies[9]["error"])

if __name__ == "__main__":
    unittest.main()
