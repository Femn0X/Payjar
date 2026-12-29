"""Real end-to-end checks; requires a built Payjar binary and internet for package installation."""
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

REPO = Path(__file__).resolve().parents[1]
BINARY = Path(os.environ.get("PAYJAR_TEST_BINARY", REPO / "target/debug" / ("Payjar.exe" if os.name == "nt" else "Payjar"))).resolve()

class BridgeIntegration(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.temp = tempfile.TemporaryDirectory()
        cls.root = Path(cls.temp.name)
        cls.env = dict(os.environ, PAYJAR_PJPM=str(REPO / "pjpm.py"),
                       PAYJAR_PYTHON=sys.executable, SDL_VIDEODRIVER="dummy",
                       SDL_AUDIODRIVER="dummy", PYGAME_HIDE_SUPPORT_PROMPT="1")
        cls.pjpm("init", "bridge_test")
        cls.pjpm("add", "python:pygame")
        cls.pjpm("add", "npm:lodash")
        if os.environ.get("PAYJAR_TEST_LUA") == "1":
            cls.pjpm("add", "lua:luafilesystem", "--as", "lfs", "--module", "lfs")

    @classmethod
    def tearDownClass(cls):
        cls.temp.cleanup()

    @classmethod
    def pjpm(cls, *args):
        subprocess.run([sys.executable, str(REPO / "pjpm.py"), *args],
                       cwd=cls.root, env=cls.env, check=True, timeout=300)

    def payjar(self, source, extra=None):
        path = self.root / "main.pj"
        path.write_text(source, encoding="utf-8")
        return subprocess.run([str(BINARY), "run"], cwd=self.root,
                              env={**self.env, **(extra or {})}, capture_output=True,
                              text=True, timeout=90)

    def output(self, source):
        result = self.payjar(source)
        self.assertEqual(result.returncode, 0, result.stderr)
        return result.stdout.splitlines()

    def test_native_module_and_python_stdlib(self):
        lines = self.output("""
import math;
import urllib.parse as urls;
public class main(@self) {
    println(math.sqrt(25));
    println(urls.urlparse("https://example.com").hostname);
}
""")
        self.assertIn("5", lines)
        self.assertIn("example.com", lines)

    def test_pygame_surface_rect_and_errors(self):
        lines = self.output("""
import pygame;
public class main(@self) {
    pygame.init();
    let screen: Any = pygame.display.set_mode([64, 48]);
    println(screen.get_width());
    let rect: Any = pygame.Rect(1, 2, 10, 20);
    let same: Any = rect;
    rect.x = 7;
    println(same.x);
    println(rect.move(3, 0).x);
    println(rect == same);
    try {
        rect.missing_method();
    } except(e) {
        println("caught foreign exception");
    }
    pygame.quit();
}
""")
        for value in ("64", "7", "10", "true", "caught foreign exception"):
            self.assertIn(value, lines)

    def test_explicit_python_runtime_nested_modules(self):
        lines = self.output("""
import "python:pygame" as pg;
import "python:collections" as co;
import "python:os.path" as paths;
public class main(@self) {
    println(pg.version.ver);
    println(pg.display.set_mode);
    println(pg.init);
    pg.init();
    let screen: Any = pg.display.set_mode([64, 48]);
    println(screen.get_width());
    pg.display.flip();
    pg.quit();
    let queue: Any = co.deque([3, 5]);
    println(queue[1]);
    println(paths.basename("example.txt"));
}
""")
        self.assertIn("64", lines)
        self.assertIn("5", lines)
        self.assertIn("example.txt", lines)
        self.assertTrue(any("set_mode" in line for line in lines), lines)


    def test_python_special_methods(self):
        lines = self.output("""
import decimal;
public class main(@self) {
    let a: Any = decimal.Decimal("1.25");
    let b: Any = decimal.Decimal("2.50");
    println(a + b);
    println(str(a));
    println(repr(a));
    println(a < b);
}
""")
        self.assertIn("3.75", lines)
        self.assertIn("1.25", lines)
        self.assertTrue(any("Decimal('1.25')" in line for line in lines), lines)
        self.assertIn("true", lines)

    def test_node_remote_arrays_and_iteration(self):
        lines = self.output("""
import lodash as ld;
public class main(@self) {
    let chunks: Any = ld.chunk([1, 2, 3, 4], 2);
    println(len(chunks));
    println(chunks[0][1]);
    let sum: Int = 0;
    for (let item in chunks) {
        sum = sum + item[0];
    }
    println(sum);
}
""")
        self.assertEqual(lines[-3:], ["2", "2", "4"])

    @unittest.skipUnless(os.environ.get("PAYJAR_TEST_LUA") == "1", "Lua integration not requested")
    def test_lua_package(self):
        lines = self.output("""
import lfs;
public class main(@self) {
    println(lfs.currentdir());
}
""")
        self.assertTrue(any(Path(line).resolve() == self.root.resolve() for line in lines), lines)

    def test_missing_runtime(self):
        result = self.payjar("import lodash; public class main(@self) {}",
                             {"PAYJAR_NODE": str(self.root / "no-node")})
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("Cannot start javascript runtime", result.stderr)

    def test_missing_module(self):
        result = self.payjar("import unknown_pjpm_module; public class main(@self) {}")
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("install with pjpm add", result.stderr)

if __name__ == "__main__":
    unittest.main()
