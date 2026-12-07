"""Offline compiled bridge integration, requiring C/C++/Go and JDK 17+."""
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

REPO = Path(__file__).resolve().parents[1]
EXAMPLES = REPO / "examples/compiled-bridges"
BINARY = Path(os.environ.get("PAYJAR_TEST_BINARY", REPO / "target/debug" /
                            ("Payjar.exe" if os.name == "nt" else "Payjar"))).resolve()


class CompiledBridges(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        temp = tempfile.TemporaryDirectory()
        cls.addClassCleanup(temp.cleanup)
        cls.root = Path(temp.name)
        cls.foreign = cls.root / "foreign"
        for language in ("c", "cpp", "go", "java"):
            (cls.foreign / language).mkdir(parents=True)
        suffix = ".dll" if os.name == "nt" else ".dylib" if sys.platform == "darwin" else ".so"
        prefix = "" if os.name == "nt" else "lib"
        shared = ["-dynamiclib"] if sys.platform == "darwin" else ["-shared"]
        pic = [] if os.name == "nt" else ["-fPIC"]
        for language, compiler, source in (
            ("c", os.environ.get("CC", "gcc"), "calculator.c"),
            ("cpp", os.environ.get("CXX", "g++"), "calculator.cpp"),
        ):
            flags = ["-std=c++17"] if language == "cpp" else ["-std=c11"]
            subprocess.run([compiler, *flags, *shared, *pic,
                            "-I" + str(REPO / "bindings/c/include"),
                            str(EXAMPLES / source), "-o",
                            str(cls.foreign / language / (prefix + "calculator" + suffix))],
                           check=True, timeout=60)
        subprocess.run(["go", "build", "-buildmode=c-shared", "-o",
                        str(cls.foreign / "go" / (prefix + "calculator" + suffix)),
                        str(EXAMPLES / "calculator.go")], check=True, timeout=180)
        subprocess.run(["javac", "-d", str(cls.foreign / "java"),
                        str(EXAMPLES / "Calculator.java")], check=True, timeout=60)

    def wire(self, language, requests):
        cmd = ([os.environ.get("PAYJAR_JAVA", "java"),
                str(REPO / "src/payjar/bridge/java.java"), str(self.foreign / "java")]
               if language == "java" else
               [sys.executable, "-I", "-S", str(REPO / "src/payjar/bridge/python.py"),
                str(self.foreign / language), "--native-local"])
        data = "\n".join(json.dumps(dict(q, id=i)) for i, q in enumerate(requests, 1))
        proc = subprocess.run(cmd, input=data + '\n{"op":"shutdown"}\n',
                              capture_output=True, text=True, timeout=60, check=True)
        self.assertTrue(all(line.startswith("PJBRIDGE ") for line in proc.stdout.splitlines()), proc.stdout)
        replies = [json.loads(line[len("PJBRIDGE "):]) for line in proc.stdout.splitlines()]
        self.assertEqual([r["id"] for r in replies], list(range(1, len(requests) + 1)))
        return replies

    def test_native_wire(self):
        for language in ("c", "cpp", "go"):
            with self.subTest(language=language):
                q = [
                    {"op": "import", "module": "calculator"},
                    {"op": "member_call", "object": 1, "name": "answer", "args": []},
                    {"op": "member_call", "object": 1, "name": "missing", "args": []},
                    {"op": "import", "module": "../escape"},
                ]
                if language == "go":
                    q.append({"op": "member_call", "object": 1, "name": "add",
                              "args": [{"int": "9007199254740993"}, {"int": "1"}]})
                r = self.wire(language, q)
                self.assertEqual(r[0]["result"], {"ref": 1})
                self.assertEqual(r[1]["result"], {"int": "42"})
                self.assertIn("error", r[2])
                self.assertIn("error", r[3])
                if language == "go":
                    self.assertEqual(r[4]["result"], {"int": "9007199254740994"})

    def test_java_wire(self):
        r = self.wire("java", [
            {"op": "import", "module": "example.Calculator"},
            {"op": "member_call", "object": 1, "name": "add",
             "args": [{"int": "9007199254740993"}, {"int": "1"}]},
            {"op": "call", "object": 1, "args": [{"int": "40"}]},
            {"op": "member_call", "object": 2, "name": "increment", "args": [{"int": "2"}]},
            {"op": "get", "object": 2, "name": "value"},
            {"op": "member_call", "object": 1, "name": "values", "args": []},
            {"op": "index_set", "object": 3, "key": {"int": "0"}, "value": {"int": "8"}},
            {"op": "index", "object": 3, "key": {"int": "0"}},
            {"op": "len", "object": 3},
            {"op": "iter", "object": 3},
            {"op": "next", "object": 4},
            {"op": "release", "objects": [2, 3, 4]},
            {"op": "get", "object": 2, "name": "value"},
            {"op": "member_call", "object": 1, "name": "fail", "args": []},
            {"op": "member_call", "object": 1, "name": "echo", "args": ["Grüße 🌍\n"]},
        ])
        self.assertEqual(r[1]["result"], {"int": "9007199254740994"})
        self.assertEqual(r[3]["result"], {"int": "42"})
        self.assertEqual(r[4]["result"], {"int": "42"})
        self.assertEqual(r[7]["result"], {"int": "8"})
        self.assertEqual(r[8]["result"], {"int": "3"})
        self.assertEqual(r[10]["result"], {"done": False, "value": {"int": "8"}})
        self.assertIn("error", r[12])
        self.assertIn("fixture error", r[13]["error"])
        self.assertEqual(r[14]["result"], "Grüße 🌍\n")

    def test_cli_mixed_project(self):
        (self.root / "config.toml").write_text("""
[package]
name = "compiled_bridge_test"
version = "0.1.0"
language = "payjar"
default-run = "main"

[[bin]]
name = "main"
path = "main.pj"

[[bin]]
name = "helper"
path = "helper.pj"
""", encoding="utf-8")
        (self.root / "helper.pj").write_text("""
import "c:calculator" as cmod;
public class main(@self) { println(cmod.answer()); }
""", encoding="utf-8")
        (self.root / "main.pj").write_text("""
import "c:calculator" as cmod;
import "c++:calculator" as cppmod;
import "go:calculator" as gomod;
import "java:example.Calculator" as jmod;
public class main(@self) {
    println(cmod.answer());
    println(cppmod.answer());
    println(gomod.add(20, 22));
    println(jmod.add(20, 22));
    let instance: Any = jmod(40);
    println(instance.increment(2));
    println(jmod.payjarAnswer());
    println(gomod.payjarAnswer());
    try { jmod.fail(); } except(e) { println("caught"); }
}
""", encoding="utf-8")
        result = subprocess.run([str(BINARY), "run"], cwd=self.root,
                                capture_output=True, text=True, timeout=90)
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(result.stdout.splitlines()[-8:], ["42"] * 7 + ["caught"])


if __name__ == "__main__":
    unittest.main()
