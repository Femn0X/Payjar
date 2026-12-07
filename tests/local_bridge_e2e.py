"""Offline Ruby/PHP worker and CLI tests (Ruby and PHP required)."""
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

FIXTURES = {
    "ruby": (".rb", """
module Fixture
  def self.add(a,b); a+b; end
  def self.values; [1,2,3]; end
  def self.identity(x); x; end
  def self.fail; raise 'fixture error'; end
end
puts 'ordinary output'
Fixture
"""),
    "php": (".php", """<?php
echo 'ordinary output';
return [
    'add' => static fn($a,$b) => $a+$b,
    'values' => static fn() => [1,2,3],
    'identity' => static fn($x) => $x,
    'fail' => static fn() => throw new RuntimeException('fixture error'),
];
"""),
}


class LocalBridges(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name)
        for language, (suffix, source) in FIXTURES.items():
            path = self.root / "foreign" / language / "nested"
            path.mkdir(parents=True)
            (path / ("fixture" + suffix)).write_text(source, encoding="utf-8")

    def test_worker_protocol(self):
        for language, (suffix, _) in FIXTURES.items():
            with self.subTest(language=language):
                script = REPO / "src/payjar/bridge" / (language + suffix)
                executable = os.environ.get("PAYJAR_" + language.upper(), language)
                requests = [
                    {"op": "import", "module": "nested/fixture"},
                    {"op": "import", "module": "nested/fixture"},
                    {"op": "member_call", "object": 1, "name": "add",
                     "args": [{"int": "9007199254740993"}, {"int": "1"}]},
                    {"op": "member_call", "object": 1, "name": "values", "args": []},
                    {"op": "index_set", "object": 2, "key": {"int": "0"}, "value": {"int": "8"}},
                    {"op": "index", "object": 2, "key": {"int": "0"}},
                    {"op": "len", "object": 2},
                    {"op": "iter", "object": 2},
                    {"op": "next", "object": 3},
                    {"op": "member_call", "object": 1, "name": "fail", "args": []},
                    {"op": "release", "objects": [2, 3]},
                    {"op": "len", "object": 2},
                    {"op": "import", "module": "../escape"},
                ]
                data = "\n".join(json.dumps(dict(q, id=i))
                                 for i, q in enumerate(requests, 1))
                result = subprocess.run(
                    [executable, str(script), str(self.root / "foreign" / language)],
                    input=data + '\n{"op":"shutdown"}\n', capture_output=True,
                    text=True, timeout=30, check=True)
                lines = result.stdout.splitlines()
                self.assertTrue(all(line.startswith("PJBRIDGE ") for line in lines), lines)
                replies = [json.loads(line[len("PJBRIDGE "):]) for line in lines]
                self.assertEqual([r["id"] for r in replies], list(range(1, len(requests)+1)))
                self.assertEqual(replies[0]["result"], replies[1]["result"])
                self.assertEqual(replies[2]["result"], {"int": "9007199254740994"})
                self.assertEqual(replies[5]["result"], {"int": "8"})
                self.assertEqual(replies[6]["result"], {"int": "3"})
                self.assertEqual(replies[8]["result"], {"done": False, "value": {"int": "8"}})
                self.assertIn("fixture error", replies[9]["error"])
                self.assertIn("error", replies[11])
                self.assertIn("error", replies[12])
                self.assertIn("ordinary output", result.stderr)

    def test_cli_imports(self):
        subprocess.run([sys.executable, str(REPO / "pjpm.py"),
                        "init", "local_bridge_test"], cwd=self.root, check=True, timeout=30)
        (self.root / "main.pj").write_text("""
import "ruby:nested.fixture" as rb;
import "php:nested.fixture" as ph;
public class main(@self) {
    println(rb.add(20, 22));
    println(ph.add(30, 12));
    let items: Any = rb.values();
    items[0] = 7;
    println(items[0]);
    let other: Any = ph.values();
    println(len(other));
    let total: Int = 0;
    for (let item in other) { total = total + item; }
    println(total);
    try { ph.fail(); } except(e) { println("caught"); }
}
""", encoding="utf-8")
        result = subprocess.run([str(BINARY), "run"],
                                cwd=self.root, capture_output=True, text=True, timeout=90)
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(result.stdout.splitlines()[-6:], ["42", "42", "7", "3", "6", "caught"])


if __name__ == "__main__":
    unittest.main()
