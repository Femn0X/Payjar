"""Offline protocol regression tests for the Python worker."""
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest
import venv

WORKER = Path(__file__).resolve().parents[1] / "src/payjar/bridge/python.py"


def request(id, op, **fields):
    return {"id": id, "op": op, **fields}


def run_worker(executable, root, queries, *, environment=False, cwd=None, env=None):
    flags = ["-I"] if environment else ["-I", "-S"]
    mode = ["--environment-python"] if environment else []
    result = subprocess.run(
        [str(executable), *flags, str(WORKER), str(root), *mode],
        input="".join(json.dumps(q) + "\n" for q in [*queries, {"op": "shutdown"}]),
        text=True, capture_output=True, check=True, timeout=30, cwd=cwd, env=env,
    )
    return [json.loads(line.removeprefix("PJBRIDGE ")) for line in result.stdout.splitlines()
            if line.startswith("PJBRIDGE ")]


class PythonWorkerTests(unittest.TestCase):
    def test_virtualenv_site_packages_and_managed_tree_are_separate(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            venv.EnvBuilder(with_pip=False).create(root / "venv")
            executable = root / "venv" / ("Scripts/python.exe" if os.name == "nt" else "bin/python")
            purelib = Path(subprocess.check_output(
                [str(executable), "-I", "-c", "import sysconfig; print(sysconfig.get_path('purelib'))"],
                text=True, timeout=30,
            ).strip())
            purelib.mkdir(parents=True, exist_ok=True)
            (purelib / "payjar_mode_fixture.py").write_text("VALUE = 20\n", encoding="utf-8")
            (root / "payjar_cwd_only_fixture.py").write_text("VALUE = 30\n", encoding="utf-8")
            managed = root / "managed"
            managed.mkdir()
            (managed / "payjar_mode_fixture.py").write_text("VALUE = 10\n", encoding="utf-8")
            queries = [
                request(1, "import", module="payjar_mode_fixture"),
                request(2, "get", object=1, name="VALUE"),
                request(3, "import", module="payjar_cwd_only_fixture"),
            ]
            env = dict(os.environ, PYTHONPATH=str(root))
            isolated = run_worker(executable, managed, queries, cwd=root, env=env)
            site = run_worker(executable, managed, queries, environment=True, cwd=root, env=env)
            self.assertEqual(isolated[1]["result"], {"int": "10"})
            self.assertEqual(site[1]["result"], {"int": "20"})
            self.assertIn("ModuleNotFoundError", isolated[2]["error"])
            self.assertIn("ModuleNotFoundError", site[2]["error"])

    def test_reference_leases_and_object_identity(self):
        with tempfile.TemporaryDirectory() as tmp:
            queries = [
                request(1, "import", module="collections", stdlib=True),
                request(2, "get", object=1, name="deque"),
                request(3, "call", object=2, args=[[{"int": "7"}]]),
                request(4, "import", module="collections", stdlib=True),
                request(5, "release", objects=[1]),
                request(6, "get", object=1, name="deque"),
                request(7, "release", objects=[1, 2, 2]),
                request(8, "get", object=1, name="deque"),
                request(9, "import", module="collections", stdlib=True),
                request(10, "member_call", object=3, name="append", args=[{"int": "8"}]),
                request(11, "index", object=3, key={"int": "1"}),
                request(12, "release", objects=[3]),
                request(13, "len", object=3),
            ]
            replies = run_worker(sys.executable, tmp, queries)
            self.assertEqual(replies[0]["result"], replies[3]["result"])
            self.assertEqual(replies[1]["result"], replies[5]["result"])
            self.assertIn("KeyError", replies[7]["error"])
            self.assertNotEqual(replies[0]["result"], replies[8]["result"])
            self.assertEqual(replies[10]["result"], {"int": "8"})
            self.assertIn("KeyError", replies[12]["error"])

    def test_nested_modules_properties_and_circular_objects(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            (root / "payjar_object_fixture.py").write_text(
                "class Box:\n    @property\n    def value(self): return 42\n"
                "cycle = []\ncycle.append(cycle)\n", encoding="utf-8"
            )
            queries = [
                request(1, "import", module="urllib.parse", stdlib=True),
                request(2, "member_call", object=1, name="urlparse", args=["https://example.com"]),
                request(3, "get", object=2, name="hostname"),
                request(4, "import", module="payjar_object_fixture"),
                request(5, "member_call", object=3, name="Box", args=[]),
                request(6, "get", object=4, name="value"),
                request(7, "get", object=3, name="cycle"),
                request(8, "index", object=5, key={"int": "0"}),
                request(9, "get", object=4, name="missing"),
            ]
            replies = run_worker(sys.executable, root, queries)
            self.assertEqual(replies[2]["result"], "example.com")
            self.assertEqual(replies[5]["result"], {"int": "42"})
            self.assertEqual(replies[6]["result"], replies[7]["result"])
            self.assertIn("AttributeError", replies[8]["error"])


if __name__ == "__main__":
    unittest.main()
