"""Execute the standalone WASI program using Wasmtime, not a mock."""
import pathlib
import subprocess
import sys
import tempfile

module = pathlib.Path(sys.argv[1]).resolve()
root = pathlib.Path(__file__).resolve().parents[3]

def run(*args, expected=0, stdout=None, diagnostic=None, directory=None):
    command = ["wasmtime", "run", "-W", "exceptions=y"]
    if directory is not None:
        command += ["--dir", str(directory)]
    result = subprocess.run([*command, str(module), *args], capture_output=True,
                            text=True, timeout=30)
    assert result.returncode == expected, (command, args, result)
    if stdout is not None:
        assert result.stdout == stdout, result
    if diagnostic is not None:
        assert diagnostic in result.stderr, result
    return result

assert run("--version").stdout.startswith("Payjar ")
run("--eval", (root / "examples/hello.pj").read_text(),
    stdout="Hello, Payjar!\nWelcome to the Payjar IDE\n")
run("--statements", "--input", "42\n", "--eval",
    'println(readi("number: "));', stdout="number: 42\n")
run("--statements", "--eval", 'try { throw "boom"; } except (e) { println(e); } finally { println("done"); }',
    stdout="boom\ndone\n")
run("--eval", "#", expected=1, diagnostic="Lexer")
run("--statements", "--eval", "println(42); sqrt(-1);", expected=1,
    stdout="42\n", diagnostic="math.sqrt")
run("--statements", "--eval", "exit(7);", expected=7, stdout="")
run("--statements", "--eval", 'readFile("secret");', expected=1, diagnostic="unavailable")
run("--eval", expected=2, diagnostic="requires source")
with tempfile.TemporaryDirectory() as temp:
    path = pathlib.Path(temp) / "hello.pj"
    path.write_text((root / "examples/hello.pj").read_text())
    run(str(path), directory=temp, stdout="Hello, Payjar!\nWelcome to the Payjar IDE\n")
    run(str(path), expected=1)
print("WASI execution, exceptions, output, exit status and preopened file tests passed")
