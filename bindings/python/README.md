# Payjar Python SDK (draft)

This adapter uses the native C ABI, not a Python implementation of the language.
Python 3.10+ and the matching platform/architecture native library are required.

From the repository root:

```sh
cargo build --release --manifest-path bindings/c/Cargo.toml
python -m pip install -e bindings/python
export PAYJAR_LIBRARY="$PWD/bindings/c/target/release/libpayjar_c.so"
python -m unittest discover -s bindings/python/tests -v
```

On macOS use libpayjar_c.dylib; on Windows use payjar_c.dll and set
PAYJAR_LIBRARY with your shell's environment syntax. Alternatively pass an
explicit library path when constructing Payjar.

```python
from payjar import Payjar, PayjarError

with Payjar(input="42\n") as engine:
    try:
        result = engine.run_statements('println(readi("Number: "));')
        print(result.stdout, end="")
    except PayjarError as error:
        print(error.kind.name, str(error), error.output.stderr)
```

Engine state persists until reset or close. Use the context manager on the
creating thread; do not share engines across threads. Returned strings are
Python-owned copies. Guest host modules remain restricted and the interpreter
is not a sandbox. Packaging native wheels and publishing to PyPI are separate
tasks; the source package intentionally requires an explicitly supplied native
library and is not published.

Run offline pjpm bundles by loading their JSON on the Python host and calling `engine.run_workspace(bundle['entry'], bundle['files'])`. Use a matching newly built native library. Older ABI v1 libraries continue to support the original single-source methods.

## Explicit Python package callbacks

Use `engine.run_with_host('println(hostCall("Demo", "double", [21]));', {"Demo": {"double": lambda n: n * 2}}, statements=True)`. Only supplied callables are allowed, for that run only. JSON-compatible arguments and results are copied; Python exceptions become runtime errors. Callbacks run synchronously in the host and must be trusted. No registry package is imported or loaded automatically, and callbacks cannot re-enter or close the active engine.
