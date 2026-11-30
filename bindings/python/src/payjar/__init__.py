"""Restricted Payjar interpreter through the native ABI v1."""
from __future__ import annotations

import ctypes as _ct
import json as _json
from collections.abc import Mapping
import os as _os
import pathlib as _path
import threading as _threading
from dataclasses import dataclass
from enum import IntEnum

__all__ = ["Payjar", "PayjarError", "ErrorKind", "ExecutionResult"]


class ErrorKind(IntEnum):
    OK = 0
    LEX = 1
    PARSE = 2
    RUNTIME = 3
    UNSUPPORTED = 4
    EXIT_REQUESTED = 5
    IO = 6
    INTERNAL = 7
    INVALID_ARGUMENT = 8


@dataclass(frozen=True)
class ExecutionResult:
    stdout: str
    stderr: str


class PayjarError(Exception):
    def __init__(self, kind: ErrorKind, message: str,
                 output: ExecutionResult, exit_code: int | None = None):
        super().__init__(message)
        self.kind = kind
        self.output = output
        self.exit_code = exit_code


class _Bytes(_ct.Structure):
    _fields_ = [("data", _ct.c_void_p), ("len", _ct.c_size_t)]

    def decode(self) -> str:
        return _ct.string_at(self.data, self.len).decode("utf-8") if self.len else ""


_HostCallback = _ct.CFUNCTYPE(_ct.c_int32, _ct.c_void_p, _ct.c_void_p, _ct.c_size_t, _ct.POINTER(_Bytes))


def _load_library(path: str | _os.PathLike[str] | None):
    path = path if path is not None else _os.environ.get("PAYJAR_LIBRARY")
    if path is None:
        import sys
        filename = {"win32": "payjar_c.dll", "darwin": "libpayjar_c.dylib"}.get(sys.platform)
        if filename is None and sys.platform.startswith("linux"):
            filename = "libpayjar_c.so"
        bundled = _path.Path(__file__).parent / "_native" / (filename or "unsupported")
        if not bundled.is_file():
            raise ValueError("no bundled native library; pass library= or set PAYJAR_LIBRARY")
        path = bundled
    lib = _ct.CDLL(str(_path.Path(path).expanduser().resolve(strict=True)))
    ptr = _ct.c_void_p
    size = _ct.c_size_t
    u8 = _ct.c_uint8
    i32 = _ct.c_int32
    signatures = {
        "pj_abi_version": ([], _ct.c_uint32),
        "pj_version": ([], _Bytes),
        "pj_engine_new": ([], ptr),
        "pj_engine_free": ([ptr], None),
        "pj_engine_reset": ([ptr], i32),
        "pj_engine_configure": ([ptr, u8, ptr, size], i32),
        "pj_run": ([ptr, ptr, size, u8], ptr),
        "pj_result_kind": ([ptr], i32),
        "pj_result_exit_code": ([ptr], i32),
        "pj_result_stdout": ([ptr], _Bytes),
        "pj_result_stderr": ([ptr], _Bytes),
        "pj_result_message": ([ptr], _Bytes),
        "pj_result_free": ([ptr], None),
    }
    # Check compatibility before invoking the remaining ABI.
    lib.pj_abi_version.argtypes = []
    lib.pj_abi_version.restype = _ct.c_uint32
    if lib.pj_abi_version() != 1:
        raise RuntimeError("unsupported Payjar native ABI; expected version 1")
    for name, (args, returns) in signatures.items():
        fn = getattr(lib, name)
        fn.argtypes = args
        fn.restype = returns
    # Optional additive ABI v1 symbol; older libraries can still run single sources.
    if hasattr(lib, 'pj_run_workspace'):
        lib.pj_run_workspace.argtypes = [ptr, ptr, size, ptr, size]
        lib.pj_run_workspace.restype = ptr
    if hasattr(lib, 'pj_run_with_host'):
        lib.pj_run_with_host.argtypes = [ptr, ptr, size, u8, ptr, size, _HostCallback, ptr]
        lib.pj_run_with_host.restype = ptr
    if hasattr(lib, 'pj_engine_set_step_limit'):
        lib.pj_engine_set_step_limit.argtypes = [ptr, u8, _ct.c_uint64]
        lib.pj_engine_set_step_limit.restype = i32
    return lib


def _buffer(text: str):
    data = text.encode("utf-8")
    # Keep a non-null allocation even for an explicitly empty input string.
    return _ct.create_string_buffer(data), len(data)


class Payjar:
    """Persistent, thread-affine engine. Use with a context manager or close()."""

    def __init__(self, *, library: str | _os.PathLike[str] | None = None,
                 debug: bool = False, input: str | None = None):
        self._lib = _load_library(library)
        self._thread = _threading.current_thread()
        self._running_host = False
        self._handle = self._lib.pj_engine_new()
        if not self._handle:
            raise RuntimeError("could not create Payjar engine")
        try:
            self.configure(debug=debug, input=input)
        except BaseException:
            self.close()
            raise

    def _check(self):
        if _threading.current_thread() is not self._thread:
            raise RuntimeError("Payjar engines must be used on their creating thread")
        if not self._handle:
            raise RuntimeError("Payjar engine is closed")
        if self._running_host:
            raise RuntimeError("cannot re-enter an engine during a host callback")

    @property
    def version(self) -> str:
        self._check()
        return self._lib.pj_version().decode()

    def configure(self, *, debug: bool = False, input: str | None = None) -> None:
        """Replace configuration without resetting interpreter state."""
        self._check()
        buf, size = (None, 0) if input is None else _buffer(input)
        status = self._lib.pj_engine_configure(self._handle, debug, buf, size)
        if status != ErrorKind.OK:
            raise PayjarError(ErrorKind(status), "configuration failed", ExecutionResult("", ""))

    def set_step_limit(self, steps: int | None) -> None:
        """Set a fresh cooperative budget for each subsequent run; None disables it."""
        self._check()
        if steps is not None and (type(steps) is not int or not 0 <= steps <= (1 << 64) - 1):
            raise ValueError("steps must be None or an unsigned 64-bit integer")
        fn = getattr(self._lib, "pj_engine_set_step_limit", None)
        if fn is None:
            raise PayjarError(ErrorKind.UNSUPPORTED, "native library lacks step budgets", ExecutionResult("", ""))
        status = fn(self._handle, steps is not None, steps or 0)
        if status != ErrorKind.OK:
            raise PayjarError(ErrorKind(status), "setting step limit failed", ExecutionResult("", ""))

    def reset(self) -> None:
        self._check()
        status = self._lib.pj_engine_reset(self._handle)
        if status != ErrorKind.OK:
            raise PayjarError(ErrorKind(status), "reset failed", ExecutionResult("", ""))

    def _run(self, source: str, statements: bool) -> ExecutionResult:
        self._check()
        buf, size = _buffer(source)
        handle = self._lib.pj_run(self._handle, buf, size, statements)
        return self._result(handle)

    def _result(self, handle) -> ExecutionResult:
        if not handle:
            raise RuntimeError("native execution returned no result")
        try:
            kind = ErrorKind(self._lib.pj_result_kind(handle))
            output = ExecutionResult(self._lib.pj_result_stdout(handle).decode(),
                                     self._lib.pj_result_stderr(handle).decode())
            if kind != ErrorKind.OK:
                code = self._lib.pj_result_exit_code(handle) if kind == ErrorKind.EXIT_REQUESTED else None
                raise PayjarError(kind, self._lib.pj_result_message(handle).decode(), output, code)
            return output
        finally:
            self._lib.pj_result_free(handle)

    def run(self, source: str) -> ExecutionResult:
        return self._run(source, False)

    def run_statements(self, source: str) -> ExecutionResult:
        return self._run(source, True)

    def run_workspace(self, entry: str, files: Mapping[str, str]) -> ExecutionResult:
        """Execute a host-owned source map; no guest filesystem access."""
        self._check()
        fn = getattr(self._lib, "pj_run_workspace", None)
        if fn is None:
            raise PayjarError(ErrorKind.UNSUPPORTED, "native library lacks workspace support; rebuild it", ExecutionResult("", ""))
        if not isinstance(entry, str) or any(not isinstance(key, str) or not isinstance(value, str) for key, value in files.items()):
            raise PayjarError(ErrorKind.INVALID_ARGUMENT, "expected entry and source strings", ExecutionResult("", ""))
        entry_buf, entry_size = _buffer(entry)
        files_buf, files_size = _buffer(_json.dumps(dict(files), ensure_ascii=False))
        return self._result(fn(self._handle, entry_buf, entry_size, files_buf, files_size))

    def run_with_host(self, source: str, packages: Mapping[str, Mapping[str, object]],
                      *, statements: bool = False) -> ExecutionResult:
        """Expose only the supplied Python callables for this execution.

        Callbacks receive decoded JSON positional arguments and return JSON-compatible
        values. The host chooses trusted callables; no automatic imports occur.
        """
        self._check()
        fn = getattr(self._lib, "pj_run_with_host", None)
        if fn is None:
            raise PayjarError(ErrorKind.UNSUPPORTED, "native library lacks host bridge support", ExecutionResult("", ""))
        table = {name: dict(functions) for name, functions in packages.items()}
        for name, functions in table.items():
            if not isinstance(name, str) or any(not isinstance(key, str) or not callable(value) for key, value in functions.items()):
                raise ValueError("host packages must map names to named callables")
        allow = {name: list(functions) for name, functions in table.items()}
        source_buf, source_len = _buffer(source)
        allow_buf, allow_len = _buffer(_json.dumps(allow))
        response_buffer = None

        @_HostCallback
        def callback(_context, data, length, response):
            nonlocal response_buffer
            try:
                request = _json.loads(_ct.string_at(data, length))
                value = table[request["package"]][request["function"]](*request["args"])
                encoded = _json.dumps(value, ensure_ascii=False, allow_nan=False)
                status = 0
            except BaseException as error:
                # Exceptions must never unwind through ctypes into Rust.
                status = 1
                try:
                    encoded = f"{type(error).__name__}: {error}"
                except BaseException:
                    # Even an exception's __str__ can raise. Always return
                    # a deterministic failure status across the ctypes ABI.
                    encoded = "host callback raised an unprintable exception"
            try:
                raw = encoded.encode("utf-8", errors="replace")
                if len(raw) > 8 * 1024 * 1024:
                    raw, status = b"host response exceeds size limit", 1
                response_buffer = _ct.create_string_buffer(raw)
                response[0] = _Bytes(_ct.cast(response_buffer, _ct.c_void_p), len(raw))
                return status
            except BaseException:
                return 1

        self._running_host = True
        try:
            return self._result(fn(self._handle, source_buf, source_len, statements,
                                   allow_buf, allow_len, callback, None))
        finally:
            self._running_host = False

    def run_file(self, path: str | _os.PathLike[str]) -> ExecutionResult:
        self._check()
        # The Python host selects the file. Guest file operations remain denied.
        try:
            source = _path.Path(path).read_text(encoding="utf-8")
        except (OSError, UnicodeError) as error:
            raise PayjarError(ErrorKind.IO, str(error), ExecutionResult("", "")) from error
        return self.run(source)

    def close(self) -> None:
        if _threading.current_thread() is not self._thread:
            raise RuntimeError("close the engine on its creating thread")
        if self._running_host:
            raise RuntimeError("cannot close an engine during a host callback")
        if self._handle:
            self._lib.pj_engine_free(self._handle)
            self._handle = None

    def __enter__(self) -> Payjar:
        self._check()
        return self

    def __exit__(self, *exc) -> None:
        self.close()

    def __del__(self):
        # Never destroy the non-Send Rust engine from a different thread.
        # Explicit close/context management is required for deterministic cleanup.
        if getattr(self, "_handle", None) and _threading.current_thread() is self._thread:
            self.close()
