import pathlib
import tempfile
import threading
import unittest

from payjar import Payjar, PayjarError, ErrorKind

ROOT = pathlib.Path(__file__).resolve().parents[3]


class SdkTests(unittest.TestCase):
    def test_file_and_version(self):
        with Payjar() as engine:
            self.assertTrue(engine.version)
            self.assertEqual(engine.run_file(ROOT / "examples/hello.pj").stdout,
                             "Hello, Payjar!\nWelcome to the Payjar IDE\n")
            with tempfile.TemporaryDirectory() as directory:
                with self.assertRaises(PayjarError) as caught:
                    engine.run_file(pathlib.Path(directory) / "missing.pj")
                self.assertEqual(caught.exception.kind, ErrorKind.IO)

    def test_state_and_isolation(self):
        with Payjar() as a, Payjar() as b:
            a.run_statements("let x:Int = 40;")
            b.run_statements("let x:Int = 7;")
            self.assertEqual(a.run_statements("x = x + 2; println(x);").stdout, "42\n")
            self.assertEqual(b.run_statements("println(x);").stdout, "7\n")
            a.reset()
            self.assertEqual(a.run_statements("let x:Int = 3; println(x);").stdout, "3\n")

    def test_errors_and_recovery(self):
        with Payjar() as engine:
            for source, kind in [
                ("#", ErrorKind.LEX), ("}", ErrorKind.PARSE),
                ("println(1); sqrt(-1);", ErrorKind.RUNTIME),
                ('readFile("missing");', ErrorKind.UNSUPPORTED),
                ("exit(7);", ErrorKind.EXIT_REQUESTED),
            ]:
                with self.assertRaises(PayjarError) as caught:
                    engine.run_statements(source)
                self.assertEqual(caught.exception.kind, kind)
                if kind == ErrorKind.RUNTIME:
                    self.assertEqual(caught.exception.output.stdout, "1\n")
                if kind == ErrorKind.EXIT_REQUESTED:
                    self.assertEqual(caught.exception.exit_code, 7)
            self.assertEqual(engine.run_statements(
                'try { throw "boom"; } except (e) { println(e); }').stdout, "boom\n")
            self.assertEqual(engine.run_statements("println(42);").stdout, "42\n")

    def test_input_unicode_and_lifetime(self):
        with Payjar(input="Grüße\n") as engine:
            result = engine.run_statements('println(readln("input: "));')
            self.assertEqual(result.stdout, "input: Grüße\n")
            engine.configure(input="")
            self.assertEqual(engine.run_statements('println(readln("input: "));').stdout, "input: \n")
            engine.configure()
            with self.assertRaises(PayjarError) as caught:
                engine.run_statements('readln("");')
            self.assertEqual(caught.exception.kind, ErrorKind.UNSUPPORTED)
        self.assertEqual(result.stdout, "input: Grüße\n")
        with self.assertRaises(RuntimeError):
            engine.run_statements("println(1);")
        engine.close()

    def test_virtual_workspace(self):
        with Payjar() as engine:
            files = {
                "src/main.pj": "import Demo; public class main(@self) { println(answer()); }",
                "Demo/init.pj": "package Demo; func answer() -> Int { return 73; }",
            }
            self.assertEqual(engine.run_workspace("src/main.pj", files).stdout, "73\n")
            with self.assertRaises(PayjarError) as caught:
                engine.run_workspace("missing.pj", files)
            self.assertEqual(caught.exception.kind, ErrorKind.UNSUPPORTED)
            self.assertEqual(engine.run_statements("println(42);").stdout, "42\n")

    def test_python_host_capabilities(self):
        with Payjar() as engine:
            source = 'println(hostCall("Demo", "double", [21]));'
            with self.assertRaises(PayjarError) as denied:
                engine.run_statements(source)
            self.assertEqual(denied.exception.kind, ErrorKind.UNSUPPORTED)
            self.assertEqual(engine.run_with_host(source, {"Demo": {"double": lambda n: n*2}}, statements=True).stdout, "42\n")
            with self.assertRaises(PayjarError) as denied:
                engine.run_statements(source)
            self.assertEqual(denied.exception.kind, ErrorKind.UNSUPPORTED)
            with self.assertRaises(PayjarError) as error:
                engine.run_with_host(source, {"Demo": {"double": lambda n: 1/0}}, statements=True)
            self.assertEqual(error.exception.kind, ErrorKind.RUNTIME)
            self.assertIn("ZeroDivisionError", str(error.exception))
            with self.assertRaises(PayjarError) as error:
                engine.run_with_host(source, {"Demo": {"double": lambda n: engine.close()}}, statements=True)
            self.assertEqual(error.exception.kind, ErrorKind.RUNTIME)
            self.assertEqual(engine.run_statements("println(7);").stdout, "7\n")
            code = 'println(hostCall("Demo", "identity", [9007199254740993]));'
            self.assertEqual(engine.run_with_host(code, {"Demo": {"identity": lambda n: n}}, statements=True).stdout, "9007199254740993\n")

    def test_host_exception_with_broken_str(self):
        class BrokenError(Exception):
            def __str__(self):
                raise RuntimeError("cannot format exception")

        def fail():
            raise BrokenError()

        with Payjar() as engine:
            with self.assertRaises(PayjarError) as caught:
                engine.run_with_host(
                    'hostCall("Demo", "fail", []);',
                    {"Demo": {"fail": fail}}, statements=True)
            self.assertEqual(caught.exception.kind, ErrorKind.RUNTIME)
            self.assertIn("unprintable exception", str(caught.exception))
            self.assertEqual(engine.run_statements("println(42);").stdout, "42\n")

    def test_step_budget(self):
        with Payjar() as engine:
            engine.set_step_limit(100)
            with self.assertRaises(PayjarError) as caught:
                engine.run_statements("println(7); while (1) {}")
            self.assertEqual(caught.exception.kind, ErrorKind.RUNTIME)
            self.assertIn("step budget", str(caught.exception))
            self.assertEqual(caught.exception.output.stdout, "7\n")
            self.assertEqual(engine.run_statements("println(42);").stdout, "42\n")
            engine.set_step_limit(None)
            with self.assertRaises(ValueError):
                engine.set_step_limit(-1)

    def test_thread_affinity(self):
        with Payjar() as engine:
            errors = []
            def worker():
                try:
                    engine.run_statements("println(1);")
                except RuntimeError as error:
                    errors.append(error)
            thread = threading.Thread(target=worker)
            thread.start()
            thread.join()
            self.assertEqual(len(errors), 1)
            self.assertEqual(engine.run_statements("println(2);").stdout, "2\n")


if __name__ == "__main__":
    unittest.main()
