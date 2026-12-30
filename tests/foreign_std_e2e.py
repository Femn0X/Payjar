"""Offline native standard-library integration (C/C++/Rust/Go toolchains)."""
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

REPO = Path(__file__).resolve().parents[1]
BINARY = Path(os.environ.get("PAYJAR_TEST_BINARY", REPO / "target/debug" /
              ("Payjar.exe" if os.name == "nt" else "Payjar"))).resolve()


class NativeStd(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        temp = tempfile.TemporaryDirectory()
        cls.addClassCleanup(temp.cleanup)
        cls.root = Path(temp.name)
        subprocess.run([sys.executable, str(REPO / "foreign_std/build.py"),
                        "--project", str(cls.root)], check=True, timeout=900)

    def test_wire(self):
        requests = [
            {"op": "import", "module": "std", "native_std": True},
            {"op": "member_call", "object": 1, "name": "sqrt", "args": [{"int": "144"}]},
            {"op": "member_call", "object": 1, "name": "pow", "args": [{"int": "2"}, {"int": "8"}]},
            {"op": "member_call", "object": 1, "name": "byteLen", "args": ["Grüße"]},
            {"op": "member_call", "object": 1, "name": "indexOf", "args": ["é\0abc", "\0a"]},
            {"op": "member_call", "object": 1, "name": "contains", "args": ["", ""]},
            {"op": "member_call", "object": 1, "name": "compare", "args": ["a", "b"]},
            {"op": "member_call", "object": 1, "name": "startsWith", "args": ["abc", "ab"]},
            {"op": "member_call", "object": 1, "name": "endsWith", "args": ["abc", "bc"]},
            {"op": "member_call", "object": 1, "name": "indexOf", "args": ["abc", "d"]},
            {"op": "member_call", "object": 1, "name": "sqrt", "args": [{"int": "-1"}]},
            {"op": "member_call", "object": 1, "name": "sqrt", "args": ["wrong"]},
            {"op": "member_call", "object": 1, "name": "pow", "args": []},
            {"op": "member_call", "object": 1, "name": "missing", "args": []},
            {"op": "import", "module": "std/math", "native_std": True},
            {"op": "member_call", "object": 2, "name": "byteLen", "args": ["x"]},
            {"op": "import", "module": "../escape", "native_std": True},
            {"op": "import", "module": "std/string", "native_std": True},
            {"op": "member_call", "object": 3, "name": "sqrt", "args": [{"int": "4"}]},
        ]
        data = "\n".join(json.dumps(dict(q, id=i)) for i, q in enumerate(requests, 1))
        for language in ("c", "cpp", "rust", "go"):
            with self.subTest(language=language):
                proc = subprocess.run(
                    [sys.executable, "-I", "-S", str(REPO / "src/payjar/bridge/python.py"),
                     str(self.root / "foreign" / language), "--native-local"],
                    input=data + '\n{"op":"shutdown"}\n', text=True,
                    capture_output=True, check=True, timeout=60)
                replies = [json.loads(line[len("PJBRIDGE "):]) for line in proc.stdout.splitlines()]
                self.assertEqual([r["id"] for r in replies], list(range(1, len(requests) + 1)))
                self.assertEqual([r["result"] for r in replies[:10]], [
                    {"ref": 1}, 12.0, 256.0, {"int": "7"}, {"int": "2"},
                    True, {"int": "-1"}, True, True, {"int": "-1"}])
                for i in (10, 11, 12, 13, 15, 16, 18):
                    self.assertIn("error", replies[i])
                self.assertEqual(replies[14]["result"], {"ref": 2})
                self.assertEqual(replies[17]["result"], {"ref": 3})

    def test_cli(self):
        (self.root / "config.toml").write_text("""
[package]
name = "native_std_test"
version = "0.1.0"
language = "payjar"
default-run = "main"

[[bin]]
name = "main"
path = "main.pj"
""", encoding="utf-8")
        (self.root / "main.pj").write_text("""
import "c:std.math" as cm;
import "c++:std.string" as cs;
import "rust:std" as rs;
import "go:std.string" as gs;
import "rust:std::env" as env;
public class main(@self) {
    println(toInt(cm.sqrt(144)));
    println(cs.indexOf("hello world", "world"));
    println(toInt(rs.pow(2, 8)));
    println(gs.byteLen("Grüße"));
    env.set_var("PAYJAR_STD_ENV_TEST", "works");
    println(env.var("PAYJAR_STD_ENV_TEST"));
    println(env.var_os("PAYJAR_STD_ENV_TEST"));
    env.remove_var("PAYJAR_STD_ENV_TEST");
    println(env.var_os("PAYJAR_STD_ENV_TEST"));
    try { env.var("PAYJAR_STD_ENV_MISSING"); } except(e) { println("missing-caught"); }
    try { cm.sqrt(-1); } except(e) { println("caught"); }
}
""", encoding="utf-8")
        proc = subprocess.run([str(BINARY), "run"], cwd=self.root, text=True,
                              capture_output=True, timeout=90)
        self.assertEqual(proc.returncode, 0, proc.stderr)
        self.assertEqual(proc.stdout.splitlines()[-9:], ["12", "6", "256", "7", "works", "works", "null", "missing-caught", "caught"])


class RustStdEnv(unittest.TestCase):
    def test_import_without_foreign_rust_build(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            (root / "config.toml").write_text("""
[package]
name = "rust_env_test"
version = "0.1.0"
language = "payjar"
default-run = "main"

[[bin]]
name = "main"
path = "main.pj"
""", encoding="utf-8")
            (root / "main.pj").write_text("""
import "rust:std::env" as env;
public class main(@self) {
    env.set_var("PAYJAR_STD_ENV_TEST", "works");
    println(env.var("PAYJAR_STD_ENV_TEST"));
    println(env.var_os("PAYJAR_STD_ENV_TEST"));
    env.remove_var("PAYJAR_STD_ENV_TEST");
    println(env.var_os("PAYJAR_STD_ENV_TEST"));
}
""", encoding="utf-8")
            self.assertFalse((root / "foreign" / "rust").exists())
            proc = subprocess.run([str(BINARY), "run"], cwd=root, text=True,
                                  capture_output=True, timeout=90)
            self.assertEqual(proc.returncode, 0, proc.stderr)
            self.assertEqual(proc.stdout.splitlines(), ["works", "works", "null"])


if __name__ == "__main__":
    unittest.main()
