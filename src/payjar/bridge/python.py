"""Persistent Python worker. The original stdout is reserved for replies."""
import importlib
import json
import math
import os
import sys
import traceback

wire = os.fdopen(os.dup(1), "w", encoding="utf-8", buffering=1)
os.dup2(2, 1)
sys.stdout = sys.stderr
sys.path.insert(0, sys.argv[1])
objects = {}
identities = {}

def encode(value):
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
        key = len(objects) + 1
        identities[id(value)] = key
        objects[key] = value
    return {"ref": key}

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

def execute(q):
    op = q["op"]
    if op == "import":
        name = q["module"]
        if q.get("stdlib") and name.split(".")[0] not in sys.stdlib_module_names:
            raise ModuleNotFoundError(f"{name}: install with pjpm add first")
        return encode(importlib.import_module(name))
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
