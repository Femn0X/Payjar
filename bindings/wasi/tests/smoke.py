"""Execute the standalone WASI program using Wasmtime, not a mock."""
import pathlib
import json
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
run("--steps", "100", "--statements", "--eval", "println(7); while (1) {}", expected=1,
    stdout="7\n", diagnostic="step budget")
run("--steps", "-1", "--eval", "unused", expected=2, diagnostic="unsigned integer")
with tempfile.TemporaryDirectory() as temp:
    path = pathlib.Path(temp) / "hello.pj"
    path.write_text((root / "examples/hello.pj").read_text())
    run(str(path), directory=temp, stdout="Hello, Payjar!\nWelcome to the Payjar IDE\n")
    run(str(path), expected=1)
with tempfile.TemporaryDirectory() as temp:
    project = pathlib.Path(temp)
    (project / "src").mkdir()
    (project / "src/main.pj").write_text("import Demo; public class main(@self) { println(answer()); }")
    installed = project / ".pjpm/packages/Demo/1.0.0"
    installed.mkdir(parents=True)
    (installed / "init.pj").write_text("package Demo; func answer() -> Int { return 42; }")
    (installed / "pjpackage.toml").write_text('[package]\nschema=2\nname="Demo"\nversion="1.0.0"\nlanguage="payjar"\n')
    record = {"name":"Demo", "version":"1.0.0", "commit":"a"*40, "path":"Demo", "sha256":"b"*64}
    (installed / ".pjpm-source.json").write_text(json.dumps(record))
    (project / "pjpm.lock").write_text(json.dumps({"lock_version":1, "packages":[record], "project_dependencies":{"Demo":"1.0.0"}}))
    (project / "config.toml").write_text('[dependencies]\nDemo="1.0.0"\n')
    subprocess.run([sys.executable, str(root / "pjpm.py"), "export-workspace", "src/main.pj", "-o", "bundle.json"],
                   cwd=project, check=True, timeout=30)
    bundle = project / "bundle.json"
    run("--workspace", str(bundle), directory=temp, stdout="42\n")
    run("--workspace", str(bundle), expected=1)
    run("--statements", "--workspace", str(bundle), expected=2, diagnostic="cannot be combined")
    bundle.write_text(json.dumps({"schema": 2, "entry": "main.pj", "files": {}}))
    run("--workspace", str(bundle), directory=temp, expected=1, diagnostic="unsupported workspace schema")
print("WASI execution, exceptions, output, exit status and offline pjpm bundle tests passed")
