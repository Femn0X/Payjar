"""Persistent Python worker. The original stdout is reserved for replies."""
import importlib
import json
import math
import os
import operator
import sys
import traceback

wire = os.fdopen(os.dup(1), "w", encoding="utf-8", buffering=1)
os.dup2(2, 1)
sys.stdout = sys.stderr
local_native = sys.argv[2:] == ["--native-local"]
native_mode = sys.argv[2:] == ["--native-rust"] or local_native
environment_mode = sys.argv[2:] == ["--environment-python"]
if sys.argv[2:] not in ([], ["--native-rust"], ["--native-local"], ["--environment-python"]):
    raise ValueError("invalid Python worker mode")
if not native_mode and not environment_mode:
    # Only the validated, project-managed runtime tree is added. Never add
    # the project cwd for explicit interpreter/site-package imports.
    sys.path.append(sys.argv[1])
objects = {}
identities = {}
references = {}
next_handle = 1

def encode(value):
    global next_handle
    if value is None or type(value) in (str, bool):
        return value
    if type(value) is int:
        if not -(2**63) <= value < 2**63:
            raise OverflowError("integer outside Payjar i64 range")
        return {"int": str(value)}
    if type(value) is float:
        if not math.isfinite(value):
            raise ValueError("nonfinite float cannot cross bridge")
        return value
    key = identities.get(id(value))
    if key is None:
        key = next_handle
        next_handle += 1
        identities[id(value)] = key
        objects[key] = value
        references[key] = 0
    references[key] += 1
    return {"ref": key}

def release(keys):
    for key in keys:
        if type(key) is not int or key not in references:
            raise ValueError("invalid remote handle release")
        references[key] -= 1
        if references[key] == 0:
            value = objects.pop(key)
            del identities[id(value)]
            del references[key]

def decode(value):
    if isinstance(value, dict):
        if "ref" in value:
            return objects[value["ref"]]
        if "int" in value:
            return int(value["int"])
        if "map" in value:
            return {k: decode(v) for k, v in value["map"].items()}
        raise ValueError("invalid bridge value")
    if isinstance(value, list):
        return [decode(v) for v in value]
    return value

class NativeModule:
    """Trusted registry cdylib, loaded in this disposable worker, not Payjar."""
    def __init__(self, name):
        import ctypes
        import pathlib
        import re
        pattern = (r"[A-Za-z_][A-Za-z0-9_]*(?:/[A-Za-z_][A-Za-z0-9_]*)*"
                   if local_native else r"[A-Za-z_][A-Za-z0-9_]*")
        if not re.fullmatch(pattern, name):
            raise ValueError("invalid native library name")
        root = pathlib.Path(sys.argv[1])
        parts = name.split("/")
        stem = parts[-1]
        filename = (stem + ".dll" if sys.platform == "win32" else
                    "lib" + stem + (".dylib" if sys.platform == "darwin" else ".so"))
        path = root.joinpath(*parts[:-1], filename)
        if (root.is_symlink() or path.is_symlink() or not path.is_file()
                or not path.resolve().is_relative_to(root.resolve())):
            instruction = ("build the project-local shared library first" if local_native
                           else "run pjpm install --approve-build")
            raise ValueError(f"missing or unsafe native library; {instruction}")
        self.library = ctypes.CDLL(str(path.resolve()))
        self.reply_type = ctypes.CFUNCTYPE(None, ctypes.c_void_p, ctypes.c_void_p, ctypes.c_size_t)
        self.invoke = self.library.payjar_call_v1
        self.invoke.argtypes = [ctypes.c_void_p, ctypes.c_size_t, self.reply_type, ctypes.c_void_p]
        self.invoke.restype = ctypes.c_int
        self.methods = {}

    def __getattr__(self, name):
        if name.startswith("_"):
            raise AttributeError(name)
        if name not in self.methods:
            def call(*args):
                import ctypes
                payload = json.dumps({"method": name, "args": args}, allow_nan=False).encode("utf-8")
                if len(payload) > 8 * 1024 * 1024:
                    raise ValueError("native request too large")
                replies = []
                reply_count = 0
                @self.reply_type
                def reply(ctx, data, size):
                    nonlocal reply_count
                    reply_count += 1
                    if reply_count == 1 and data and 0 < size <= 8 * 1024 * 1024:
                        replies.append(ctypes.string_at(data, size))
                buf = ctypes.create_string_buffer(payload)
                status = self.invoke(ctypes.cast(buf, ctypes.c_void_p), len(payload), reply, None)
                if reply_count != 1 or len(replies) != 1:
                    raise ValueError("native ABI must return exactly one valid reply")
                def reject_constant(token):
                    raise ValueError(f"invalid native JSON constant: {token}")
                result = json.loads(replies[0].decode("utf-8"), parse_constant=reject_constant)
                if status != 0:
                    raise RuntimeError(str(result))
                return result
            self.methods[name] = call
        return self.methods[name]

    def __str__(self):
        return "<native ABI module>" if local_native else "<native Rust module>"

class RustStdEnvModule:
    """Small, explicit std::env surface implemented without a compiled adapter."""
    def __init__(self):
        import os
        def home_dir():
            path = os.path.expanduser("~")
            return path if path != "~" else None

        def remove_var(key):
            os.environ.pop(key, None)

        self._methods = {
            "var": lambda key: os.environ[key],
            "var_os": lambda key: os.environ.get(key),
            "current_dir": lambda: os.getcwd(),
            "temp_dir": lambda: __import__("tempfile").gettempdir(),
            "home_dir": home_dir,
            "vars": lambda: [list(item) for item in os.environ.items()],
            "set_var": lambda key, value: os.environ.__setitem__(key, value),
            "remove_var": remove_var,
        }

    def __getattr__(self, name):
        if name not in self._methods:
            raise AttributeError(f"unknown std::env function: {name}")
        return self._methods[name]

    def __str__(self):
        return "<Rust std::env module>"


class NativeStdModule:
    """Curated typed ABI, separate from arbitrary JSON-dispatch libraries."""
    def __init__(self, name):
        import ctypes
        import pathlib

        if not local_native or name not in ("std", "std/math", "std/string"):
            raise ValueError("invalid native standard library selector")
        root = pathlib.Path(sys.argv[1])
        folder = root / "std"
        filename = ("payjar_std.dll" if sys.platform == "win32" else
                    "libpayjar_std" + (".dylib" if sys.platform == "darwin" else ".so"))
        path = folder / filename
        if (root.is_symlink() or folder.is_symlink() or path.is_symlink()
                or not path.is_file() or not path.resolve().is_relative_to(root.resolve())):
            raise ValueError("missing or unsafe native std library; run foreign_std/build.py explicitly")
        self._lib = ctypes.CDLL(str(path.resolve()))
        version = self._lib.pjstd_abi_version
        version.argtypes = []
        version.restype = ctypes.c_uint32
        if version() != 1:
            raise ValueError("unsupported native standard library ABI")
        self._methods = {}
        if name in ("std", "std/math"):
            for method in ("sqrt", "sin", "cos", "tan", "floor", "ceil", "abs", "log", "exp"):
                self._bind_math(method, 1)
            for method in ("pow", "hypot"):
                self._bind_math(method, 2)
        if name in ("std", "std/string"):
            self._bind_string("byteLen", "byte_len", 1, ctypes.c_size_t)
            self._bind_string("compare", "compare", 2, ctypes.c_int32)
            self._bind_string("indexOf", "find", 2, ctypes.c_int64)
            self._bind_string("startsWith", "starts_with", 2, ctypes.c_int32, bool)
            self._bind_string("endsWith", "ends_with", 2, ctypes.c_int32, bool)
            self._methods["contains"] = lambda a, b: self._methods["indexOf"](a, b) >= 0

    def _bind_math(self, name, count):
        import ctypes
        fn = getattr(self._lib, "pjstd_" + name)
        fn.argtypes = [ctypes.c_double] * count
        fn.restype = ctypes.c_double

        def call(*args):
            if len(args) != count or any(type(a) not in (int, float) for a in args):
                raise TypeError(f"{name} expects {count} numeric argument(s)")
            values = [float(a) for a in args]
            if not all(math.isfinite(a) for a in values):
                raise ValueError("nonfinite math argument")
            result = fn(*values)
            if not math.isfinite(result):
                raise ValueError(f"{name}: result is outside finite float range")
            return result
        self._methods[name] = call

    def _bind_string(self, name, symbol, count, restype, convert=lambda x: x):
        import ctypes
        fn = getattr(self._lib, "pjstd_" + symbol)
        fn.argtypes = [ctypes.c_char_p, ctypes.c_size_t] * count
        fn.restype = restype

        def call(*args):
            if len(args) != count or any(type(a) is not str for a in args):
                raise TypeError(f"{name} expects {count} string argument(s)")
            data = [a.encode("utf-8") for a in args]
            flat = [item for value in data for item in (value, len(value))]
            return convert(fn(*flat))
        self._methods[name] = call

    def __getattr__(self, name):
        if name not in self._methods:
            raise AttributeError(f"unknown native std method: {name}")
        return self._methods[name]

    def __str__(self):
        return "<native standard library module>"

native_modules = {}

def execute(q):
    op = q["op"]
    if op == "import":
        name = q["module"]
        if native_mode:
            if q.get("stdlib"):
                raise ValueError("native standard library import is not supported")
            is_std = q.get("native_std", False)
            key = (name, is_std)
            if key not in native_modules:
                if is_std and name == "std.env":
                    native_modules[key] = RustStdEnvModule()
                else:
                    native_modules[key] = NativeStdModule(name) if is_std else NativeModule(name)
            return encode(native_modules[key])
        if q.get("stdlib") and name.split(".")[0] not in sys.stdlib_module_names:
            raise ModuleNotFoundError(f"{name}: install with pjpm add first")
        try:
            return encode(importlib.import_module(name))
        except ModuleNotFoundError as exc:
            instruction = (
                "install the dependency in the PAYJAR_PYTHON interpreter or use pjpm add python:PACKAGE"
                if environment_mode else "install with pjpm add python:PACKAGE or run pjpm install"
            )
            raise ModuleNotFoundError(f"{exc}; {instruction}", name=exc.name) from exc
    if op == "release":
        release(q["objects"])
        return None
    obj = objects[q["object"]]
    if op == "get":
        return encode(getattr(obj, q["name"]))
    if op == "set":
        setattr(obj, q["name"], decode(q["value"]))
        return None
    if op == "call":
        return encode(obj(*decode(q["args"])))
    if op == "member_call":
        return encode(getattr(obj, q["name"])(*decode(q["args"])))
    if op == "index":
        return encode(obj[decode(q["key"])])
    if op == "index_set":
        obj[decode(q["key"])] = decode(q["value"])
        return None
    if op == "iter":
        return encode(iter(obj))
    if op == "next":
        try:
            return {"done": False, "value": encode(next(obj))}
        except StopIteration:
            return {"done": True}
    if op == "len":
        return encode(len(obj))
    if op == "display":
        return str(obj)
    if op == "repr":
        return repr(obj)
    if op == "binary":
        methods = {
            "+": ("__add__", "__radd__"), "-": ("__sub__", "__rsub__"),
            "*": ("__mul__", "__rmul__"), "/": ("__truediv__", "__rtruediv__"),
            "//": ("__floordiv__", "__rfloordiv__"), "%": ("__mod__", "__rmod__"),
            "**": ("__pow__", "__rpow__"), "@": ("__matmul__", "__rmatmul__"),
            "&": ("__and__", "__rand__"), "|": ("__or__", "__ror__"),
            "^": ("__xor__", "__rxor__"), "<<": ("__lshift__", "__rlshift__"),
            ">>": ("__rshift__", "__rrshift__"), "==": ("__eq__", "__eq__"),
            "!=": ("__ne__", "__ne__"), "<": ("__lt__", "__gt__"),
            "<=": ("__le__", "__ge__"), ">": ("__gt__", "__lt__"),
            ">=": ("__ge__", "__le__"),
        }
        pair = methods.get(q["operator"])
        if pair is None:
            raise TypeError("unsupported operator: " + q["operator"])
        other = decode(q["value"])
        first, second = pair if not q.get("reflected") else (pair[1], pair[0])
        result = getattr(obj, first)(other)
        if result is NotImplemented:
            result = getattr(other, second)(obj)
        if result is NotImplemented:
            raise TypeError("unsupported operand type(s) for " + q["operator"])
        return encode(result)
    raise ValueError("unknown bridge operation")

for line in sys.stdin:
    q = {}
    try:
        q = json.loads(line)
        if q["op"] == "shutdown":
            break
        reply = {"id": q["id"], "result": execute(q)}
    except Exception as exc:
        reply = {"id": q.get("id"), "error": f"{type(exc).__name__}: {exc}"}
    wire.write("PJBRIDGE " + json.dumps(reply, ensure_ascii=True, allow_nan=False) + "\n")
