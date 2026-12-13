#!/usr/bin/env python3
"""Payjar package manager (pjpm). Requires Python 3.11+; standard library only."""
from __future__ import annotations
import argparse, functools, hashlib, io, json, os, re, shutil, stat, subprocess, sys, tempfile, tomllib, urllib.error, urllib.parse, urllib.request, zipfile
from pathlib import Path, PurePosixPath

VERSION = "0.4.0"
REGISTRY = os.environ.get("PJPM_REGISTRY", "https://github.com/Femn0X/Payjar-Packages")
API = "https://api.github.com"
LOCK = "pjpm.lock"
MANIFEST = "pjpackage.toml"
CONFIG = "config.toml"
LEGACY = "package.toml"

class PjpmError(Exception): pass

def http(url, binary=False, missing_ok=False):
    req = urllib.request.Request(url, headers={"User-Agent":"pjpm/0.3", "Accept":"application/vnd.github+json"})
    try:
        with urllib.request.urlopen(req, timeout=30) as res:
            limit = 128 * 1024 * 1024 if binary else 8 * 1024 * 1024
            data = res.read(limit + 1)
            if len(data) > limit:
                raise PjpmError("registry response exceeds size limit")
            return data if binary else data.decode("utf-8")
    except urllib.error.HTTPError as e:
        if missing_ok and e.code == 404:
            return None
        raise PjpmError(f"request failed: {url}: {e}") from e
    except Exception as e:
        raise PjpmError(f"request failed: {url}: {e}") from e

def safe_name(name):
    if not isinstance(name, str) or not re.fullmatch(r"[a-zA-Z0-9][a-zA-Z0-9._-]*", name) or name in (".", ".."):
        raise PjpmError(f"invalid package name: {name!r}")
    return name

def safe_version(version):
    if not isinstance(version, str) or not re.fullmatch(r"[0-9A-Za-z][0-9A-Za-z._+-]*", version):
        raise PjpmError(f"invalid package version: {version!r}")
    return version


def load_manifest(root=Path(".")):
    config = root / CONFIG
    if config.is_file():
        data = tomllib.loads(config.read_text(encoding="utf-8"))
        if "package" in data:
            pkg = data["package"]
            if not isinstance(pkg, dict):
                raise PjpmError("config.toml [package] must be a table")
            name = safe_name(pkg.get("name", ""))
            version = safe_version(pkg.get("version", ""))
            language = pkg.get("language", "payjar")
            if not isinstance(language, str) or not language:
                raise PjpmError("package.language must be a nonempty string")
            bins = data.get("bin", [])
            if isinstance(bins, dict):
                bins = [bins]
            if not isinstance(bins, list) or any(not isinstance(item, dict) for item in bins):
                raise PjpmError("bin must be a table or array of tables")
            for item in bins:
                if not all(isinstance(item.get(key), str) and item[key] for key in ("name", "path")):
                    raise PjpmError("binary targets require nonempty name and path strings")
            default = pkg.get("default-run")
            if default is not None and (not isinstance(default, str) or not any(item["name"] == default for item in bins)):
                raise PjpmError("package.default-run must name a binary")
            selected = next((b for b in bins if b.get("name") == default), None) if default else (bins[0] if len(bins) == 1 else None)
            lib = data.get("lib")
            if lib is not None and (not isinstance(lib, dict) or not all(isinstance(lib.get(key), str) and lib[key] for key in ("name", "path"))):
                raise PjpmError("lib must be a table with nonempty name and path strings")
            for key in ("dependencies", "build"):
                if not isinstance(data.get(key, {}), dict):
                    raise PjpmError(f"{key} must be a table")
            runtime = {"adapter": language, "entry": selected.get("path") if selected else None}
            return {"format": "config", "name": name, "version": version, "language": language,
                    "kind": "executable" if bins else "library", "description": pkg.get("description", ""),
                    "build": data.get("build", {}), "runtime": runtime,
                    "dependencies": data.get("dependencies", {}), "raw": data, "lib": lib}
    v2 = root / MANIFEST
    old = root / LEGACY
    if v2.exists():
        try: data = tomllib.loads(v2.read_text(encoding="utf-8"))
        except Exception as e: raise PjpmError(f"invalid {MANIFEST}: {e}")
        p = data.get("package", {})
        if not isinstance(p, dict) or p.get("schema") != 2: raise PjpmError("pjpackage.toml must declare [package].schema = 2")
        for key in ("name","version","language"):
            if not isinstance(p.get(key), str) or not p[key]: raise PjpmError(f"missing [package].{key}")
        safe_name(p["name"])
        if not re.fullmatch(r"\d+\.\d+\.\d+(?:-[0-9A-Za-z.-]+)?(?:\+[0-9A-Za-z.-]+)?", p["version"]):
            raise PjpmError("package.version must be SemVer (for example 1.2.3)")
        p["kind"] = p.get("kind", "library")
        return {"format":"v2", "name":p["name"], "version":p["version"], "language":p["language"].lower(),
                "description":p.get("description",""), "kind":p["kind"], "build":data.get("build",{}),
                "runtime":data.get("runtime",{}), "dependencies":data.get("dependencies",{}), "raw":data}
    if old.exists():
        try: d = tomllib.loads(old.read_text(encoding="utf-8"))
        except Exception as e: raise PjpmError(f"invalid legacy package.toml: {e}")
        name = root.resolve().name
        return {"format":"legacy", "name":name, "version":safe_version(str(d.get("version","0.0.0"))),
                "language":str(d.get("language","payjar")).lower(), "description":str(d.get("description","")),
                "kind":"library", "build":{"adapter":str(d.get("language","payjar")).lower(),"legacy_build":d.get("build")},
                "runtime":{"adapter":str(d.get("language","payjar")).lower(),"entry":"init.pj"},
                "dependencies":{}, "raw":d}
    if (root / "init.pj").exists():
        return {"format":"legacy-init", "name":root.resolve().name, "version":"0.0.0", "language":"payjar",
                "description":"", "kind":"library", "build":{}, "runtime":{"adapter":"payjar","entry":"init.pj"},
                "dependencies":{}, "raw":{}}
    raise PjpmError(f"no {MANIFEST}, {LEGACY}, or init.pj found in {root}")

def registry_repo():
    u = urllib.parse.urlparse(REGISTRY)
    if u.netloc != "github.com": raise PjpmError("PJPM_REGISTRY must be a GitHub repository URL")
    return u.path.strip("/").removesuffix(".git")

def registry_dirs():
    repo = registry_repo()
    data = json.loads(http(f"{API}/repos/{repo}/git/trees/HEAD?recursive=1"))
    roots = set()
    for item in data.get("tree", []):
        parts = item.get("path", "").split("/")
        if len(parts) == 2 and item.get("type") == "blob" and parts[1] in (MANIFEST, LEGACY, "init.pj"):
            roots.add(parts[0])
    return sorted(roots | set(registry_index()))


def safe_registry_path(path):
    if not isinstance(path, str) or not path or "\\" in path:
        raise PjpmError(f"invalid registry source path: {path!r}")
    p = PurePosixPath(path)
    if p.is_absolute() or any(x in (".", "..", "") for x in path.split("/")):
        raise PjpmError(f"unsafe registry source path: {path!r}")
    return path


@functools.lru_cache(maxsize=1)
def registry_index():
    repo = registry_repo()
    raw = http(f"https://raw.githubusercontent.com/{repo}/main/releases.json", missing_ok=True)
    if raw is None:
        return {}
    try:
        doc = json.loads(raw)
        if not isinstance(doc, dict) or doc.get("schema") != 1 or not isinstance(doc.get("packages"), dict):
            raise ValueError("expected schema 1 and packages object")
        for name, versions in doc["packages"].items():
            safe_name(name)
            if not isinstance(versions, dict) or not versions:
                raise ValueError(f"{name}: versions must be a nonempty object")
            for version, entry in versions.items():
                if not isinstance(version, str) or not re.fullmatch(r"\d+\.\d+(?:\.\d+(?:-[0-9A-Za-z.-]+)?(?:\+[0-9A-Za-z.-]+)?)?", version) or not isinstance(entry, dict):
                    raise ValueError(f"{name}: invalid release record")
                commit = entry.get("commit")
                if not isinstance(commit, str) or not re.fullmatch(r"[0-9a-f]{40}", commit):
                    raise ValueError(f"{name}@{version}: release must use a full immutable commit SHA")
                safe_registry_path(entry.get("path"))
        return doc["packages"]
    except (ValueError, TypeError, PjpmError) as e:
        raise PjpmError(f"invalid registry releases.json: {e}") from e


def read_registry_manifest(name, ref, path):
    safe_name(name)
    safe_registry_path(path)
    if ref != "main" and not re.fullmatch(r"[0-9a-f]{40}", ref):
        raise PjpmError("package source must be the legacy main branch or an immutable commit SHA")
    repo = registry_repo()
    base = f"https://raw.githubusercontent.com/{repo}/{ref}/{urllib.parse.quote(path, safe='/')}"
    for filename in (CONFIG, MANIFEST, LEGACY):
        raw = http(f"{base}/{filename}", missing_ok=True)
        if raw is None:
            continue
        try:
            data = tomllib.loads(raw)
        except (ValueError, TypeError) as e:
            raise PjpmError(f"{name}: invalid {filename} at {ref}: {e}") from e
        if filename == CONFIG and "package" not in data:
            continue
        if filename in (CONFIG, MANIFEST):
            pkg = data.get("package", {})
            if not isinstance(pkg, dict) or (filename == MANIFEST and pkg.get("schema") != 2) or pkg.get("name") != name:
                raise PjpmError(f"{name}: v2 manifest schema or name mismatch at {ref}")
            version = pkg.get("version")
            if not isinstance(version, str) or not re.fullmatch(r"\d+\.\d+\.\d+(?:-[0-9A-Za-z.-]+)?(?:\+[0-9A-Za-z.-]+)?", version):
                raise PjpmError(f"{name}: v2 release version must be SemVer")
            deps = data.get("dependencies", {})
            language = pkg.get("language", "payjar" if filename == CONFIG else "unknown")
        else:
            version = safe_version(str(data.get("version", "0.0.0")))
            deps = {}
            language = data.get("language", "payjar")
        if not isinstance(deps, dict) or any(not isinstance(x, str) for x in deps.values()):
            raise PjpmError(f"{name}: dependencies must map package names to constraint strings")
        return {"name": name, "version": version, "language": language,
                "manifest": filename, "dependencies": deps,
                "commit": None if ref == "main" else ref, "path": path}
    if http(f"{base}/init.pj", missing_ok=True) is not None:
        return {"name": name, "version": "0.0.0", "language": "payjar",
                "manifest": "init.pj", "dependencies": {},
                "commit": None if ref == "main" else ref, "path": path}
    raise PjpmError(f"package {name!r} has no manifest or init.pj at {ref}:{path}")


def version_sort_key(version):
    # Legacy package.toml may use major.minor rather than major.minor.patch.
    match = re.fullmatch(r"(\d+)\.(\d+)(?:\.(\d+))?(?:-([0-9A-Za-z.-]+))?(?:\+[0-9A-Za-z.-]+)?", version)
    if not match:
        return (-1, -1, -1, 0, ())
    pre = match.group(4)
    identifiers = tuple((0, int(p)) if p.isdigit() else (1, p) for p in pre.split(".")) if pre else ()
    return (int(match[1]), int(match[2]), int(match[3] or 0), 0 if pre else 1, identifiers)


def registry_candidates(name):
    safe_name(name)
    entries = registry_index().get(name)
    if entries is None:
        return [read_registry_manifest(name, "main", name)]
    releases = []
    for version, entry in entries.items():
        meta = read_registry_manifest(name, entry["commit"], entry["path"])
        if meta["version"] != version:
            raise PjpmError(f"{name}@{version}: index version differs from pinned manifest version {meta['version']}")
        releases.append(meta)
    return sorted(releases, key=lambda meta: version_sort_key(meta["version"]), reverse=True)


def registry_manifest(name, constraint="*"):
    candidates = registry_candidates(name)
    for meta in candidates:
        if version_ok(meta["version"], constraint):
            return meta
    raise PjpmError(f"{name}: no version satisfies {constraint!r}; available: {', '.join(x['version'] for x in candidates)}")

def parse_spec(spec):
    if "@" in spec:
        name, constraint=spec.rsplit("@",1)
        return safe_name(name), constraint or "*"
    return safe_name(spec), "*"

def version_ok(version, constraint):
    if constraint in ("", "*", "latest"):
        return True
    value = version_sort_key(version)
    for part in (x.strip() for x in constraint.split(",")):
        if not part or part in ("*", "latest"):
            continue
        op = next((x for x in (">=", "<=", "!=", ">", "<", "^", "~", "=") if part.startswith(x)), "")
        raw = part[len(op):].strip()
        bound = version_sort_key(raw)
        if op in ("", "="):
            ok = version == raw
        elif op == "!=":
            ok = version != raw
        elif value[0] < 0 or bound[0] < 0:
            ok = False
        elif op == "^":
            major, minor, patch = bound[:3]
            if major > 0:
                upper = (major + 1, 0, 0)
            elif minor > 0:
                upper = (0, minor + 1, 0)
            else:
                upper = (0, 0, patch + 1)
            ok = value >= bound and value[:3] < upper
        elif op == "~":
            ok = value >= bound and value[:2] == bound[:2]
        elif op == ">=":
            ok = value >= bound
        elif op == "<=":
            ok = value <= bound
        elif op == ">":
            ok = value > bound
        else:
            ok = value < bound
        if not ok:
            return False
    return True

def project_dependencies(manifest_dependencies=None):
    """Merge project v2 dependencies with config.toml [dependencies]."""
    dependencies = {}
    if Path(MANIFEST).is_file() or Path(LEGACY).is_file() or Path("init.pj").is_file():
        dependencies.update(load_manifest()["dependencies"] if manifest_dependencies is None else manifest_dependencies)
    config = Path("config.toml")
    if config.is_file():
        try:
            data = tomllib.loads(config.read_text(encoding="utf-8"))
        except (ValueError, OSError) as e:
            raise PjpmError(f"invalid config.toml: {e}") from e
        if "package" in data:
            dependencies = {}
        declared = manifest_dependencies if "package" in data and manifest_dependencies is not None else data.get("dependencies", {})
        if not isinstance(declared, dict):
            raise PjpmError("config.toml [dependencies] must be a TOML table")
        for name, constraint in declared.items():
            safe_name(name)
            validate_dependency(name, constraint)
            if name in dependencies and dependencies[name] != constraint:
                if isinstance(constraint, dict) or isinstance(dependencies[name], dict):
                    raise PjpmError(f"{name}: conflicting dependency declarations")
                constraint = f"{dependencies[name]},{constraint}"
            dependencies[name] = constraint
    for name, constraint in dependencies.items():
        safe_name(name)
        validate_dependency(name, constraint)
    if not dependencies and not (Path(MANIFEST).exists() or Path(LEGACY).exists()
                                 or Path("init.pj").exists() or config.is_file()):
        raise PjpmError("no project manifest or config.toml found in the current directory")
    return dependencies


def validate_dependency(name, spec):
    if isinstance(spec, str) and spec.strip():
        return
    if isinstance(spec, dict) and set(spec) <= {"path", "version"}:
        path, version = spec.get("path"), spec.get("version", "*")
        if isinstance(path, str) and path and not Path(path).is_absolute() and isinstance(version, str) and version.strip():
            return
    raise PjpmError(f"{name}: expected a nonempty version constraint string or relative path dependency")


def library_entry(root, manifest):
    lib = manifest.get("lib")
    entry = lib.get("path") if isinstance(lib, dict) else "init.pj"
    if not isinstance(entry, str) or not entry:
        raise PjpmError("invalid library entry path")
    path = Path(entry)
    if path.is_absolute() or ".." in path.parts or path.suffix != ".pj":
        raise PjpmError("library entry must be a relative .pj file inside the package")
    resolved = (root / path).resolve()
    if not resolved.is_relative_to(root.resolve()) or not resolved.is_file():
        raise PjpmError(f"missing or unsafe library entry: {entry}")
    return resolved


def dependency_graph_inputs(dependencies):
    """Expand explicit local libraries; never execute package code here."""
    remote, local, visiting, versions = {}, {}, {Path.cwd().resolve()}, {}
    def walk(declared, root, depth):
        if depth > 64:
            raise PjpmError("local dependency graph exceeds depth limit")
        if not isinstance(declared, dict):
            raise PjpmError("dependencies must be a table")
        for name, spec in sorted(declared.items()):
            safe_name(name)
            validate_dependency(name, spec)
            if isinstance(spec, dict):
                folder = (root / spec["path"]).resolve()
                if folder in visiting:
                    raise PjpmError(f"local dependency cycle involving {name}")
                manifest = load_manifest(folder)
                if manifest["language"] != "payjar" or manifest["kind"] != "library" or manifest["name"] != name:
                    raise PjpmError(f"{name}: path dependency must name a matching Payjar library")
                if not version_ok(manifest["version"], spec.get("version", "*")):
                    raise PjpmError(f"{name}: local version does not satisfy requested version")
                library_entry(folder, manifest)
                if name in local:
                    if local[name] != folder:
                        raise PjpmError(f"{name}: conflicting local dependency paths")
                    continue
                local[name], versions[name] = folder, manifest["version"]
                visiting.add(folder)
                walk(manifest["dependencies"], folder, depth + 1)
                visiting.remove(folder)
            elif depth == 0 and (root / name / "init.pj").is_file():
                local[name] = (root / name).resolve()
            else:
                remote[name] = f"{remote[name]},{spec}" if name in remote else spec
    walk(dependencies, Path.cwd(), 0)
    for name in sorted(set(remote) & set(local)):
        if name in versions and not version_ok(versions[name], remote[name]):
            raise PjpmError(f"{name}: local version conflicts with a registry requirement")
        del remote[name]
    return remote, local


def remote_dependencies(dependencies):
    return dependency_graph_inputs(dependencies)[0]


def read_lock():
    path = Path(LOCK)
    if not path.is_file():
        return {}
    try:
        value = json.loads(path.read_text(encoding="utf-8"))
    except (ValueError, OSError) as e:
        raise PjpmError(f"invalid {LOCK}: {e}") from e
    if not isinstance(value, dict) or not isinstance(value.get("packages", []), list):
        raise PjpmError(f"invalid {LOCK}: expected object with packages list")
    return value


def cached_sources_present(root):
    # A source marker alone is not enough: a deleted package entry must trigger
    # restoration, even if the cached marker still agrees with the lock.
    try:
        for name in (CONFIG, MANIFEST, LEGACY, "init.pj"):
            if (root / name).is_symlink():
                return False
        manifest = load_manifest(root)
        if manifest["language"] == "payjar":
            library_entry(root, manifest)
            return True
        return True
    except (PjpmError, OSError, ValueError, TypeError):
        return False


def packages_ready(requirements):
    """No network is needed if the exact dependency set and cached packages match the lock."""
    lock = read_lock()
    if lock.get("lock_version") != 1 or lock.get("project_dependencies") != requirements:
        return False
    records = lock.get("packages", [])
    try:
        pinned = locked_records()
    except (PjpmError, TypeError, ValueError):
        return False
    if any(name not in pinned or not version_ok(pinned[name].get("version", ""), constraint)
           for name, constraint in requirements.items()):
        return False
    for item in records:
        if not isinstance(item, dict):
            return False
        try:
            name = safe_name(item["name"])
            version = safe_version(item["version"])
        except (KeyError, PjpmError, TypeError):
            return False
        try:
            source_file = checked_cache_directory(name, version) / ".pjpm-source.json"
        except PjpmError:
            return False
        if source_file.is_symlink() or not source_file.is_file():
            return False
        try:
            if json.loads(source_file.read_text(encoding="utf-8")) != item or not cached_sources_present(source_file.parent):
                return False
        except (OSError, ValueError):
            return False
    return True


def atomic_write(path, text):
    """Replace one metadata file atomically, never following an existing link."""
    path = Path(path)
    try:
        existing = path.lstat()
    except FileNotFoundError:
        mode = None
    else:
        if stat.S_ISLNK(existing.st_mode):
            raise PjpmError(f"refusing to replace linked metadata: {path}")
        if not stat.S_ISREG(existing.st_mode):
            raise PjpmError(f"refusing to replace non-file metadata: {path}")
        mode = stat.S_IMODE(existing.st_mode) & 0o777
    temp = None
    try:
        with tempfile.NamedTemporaryFile(
            mode="w", encoding="utf-8", newline="\n", prefix=f".{path.name}-",
            dir=path.parent, delete=False,
        ) as stream:
            temp = Path(stream.name)
            stream.write(text)
            stream.flush()
            if mode is not None:
                temp.chmod(mode)
            os.fsync(stream.fileno())
        # Commit point: after successful replacement there is nothing to clean.
        os.replace(temp, path)
    except BaseException as error:
        if temp is not None:
            try:
                temp.unlink(missing_ok=True)
            except OSError as cleanup_error:
                error.add_note(f"Could not remove temporary metadata {temp}: {cleanup_error}")
        raise


def edit_dependency(text, name, constraint):
    """Edit a simple dependencies table while preserving other TOML sections."""
    original = tomllib.loads(text)
    expected = dict(original.get("dependencies", {}))
    if constraint is None:
        expected.pop(name, None)
    else:
        expected[name] = constraint
    lines = text.splitlines(keepends=True)
    newline = "\r\n" if "\r\n" in text else "\n"
    table_start = next((i for i, line in enumerate(lines)
                        if re.fullmatch(r"\s*\[dependencies\]\s*(?:#.*)?", line.rstrip("\r\n"))), None)
    if table_start is None:
        if original.get("dependencies") is not None:
            raise PjpmError("edit requires a regular [dependencies] table; inline or dotted tables must be edited manually")
        if lines and not lines[-1].endswith(("\r", "\n")):
            lines[-1] += newline
        lines.append(newline + "[dependencies]" + newline)
        table_start = len(lines) - 1
    table_end = next((i for i in range(table_start + 1, len(lines))
                      if lines[i].lstrip().startswith("[")), len(lines))
    target = None
    for i in range(table_start + 1, table_end):
        try:
            assignment = tomllib.loads(lines[i])
        except tomllib.TOMLDecodeError:
            continue
        if name in assignment:
            target = i
            break
    if name in original.get("dependencies", {}) and target is None:
        raise PjpmError(f"cannot edit multiline or dotted dependency {name}; edit it manually")
    if constraint is None:
        if target is not None:
            del lines[target]
    else:
        assignment = f"{json.dumps(name)} = {json.dumps(constraint, ensure_ascii=False)}{newline}"
        if target is None:
            if table_end and not lines[table_end-1].endswith(("\n", "\r")):
                lines[table_end-1] += newline
            lines.insert(table_end, assignment)
        else:
            lines[target] = assignment
    result = "".join(lines)
    intended = dict(original)
    intended["dependencies"] = expected
    if tomllib.loads(result) != intended:
        raise PjpmError("dependency edit would alter unrelated TOML values; edit the manifest manually")
    return result


def add_dependency(name, constraint):
    path = Path(MANIFEST)
    if not path.is_file():
        raise PjpmError("pjpm add requires a v2 pjpackage.toml; run pjpm init first")
    atomic_write(path, edit_dependency(path.read_bytes().decode("utf-8"), name, constraint))

def project_root():
    return Path.cwd()

def checked_cache_directory(name, version):
    """Reject pre-existing symlinks/junctions anywhere in the cache path."""
    root = Path(".pjpm")
    dest = root / "packages" / name / version
    for folder in (root, root / "packages", dest.parent, dest):
        if folder.is_symlink() or (hasattr(folder, "is_junction") and folder.is_junction()):
            raise PjpmError(f"unsafe installation directory: {folder}")
        if folder.exists() and not folder.is_dir():
            raise PjpmError(f"invalid installation directory: {folder}")
    return dest


def checked_archive_parts(filename):
    """Use portable paths, rejecting ambiguous Windows and POSIX spellings."""
    raw = filename.rstrip("/")
    parts = raw.split("/")
    reserved = {"CON", "PRN", "AUX", "NUL", *(f"COM{i}" for i in range(1, 10)), *(f"LPT{i}" for i in range(1, 10))}
    if any(not part or part in (".", "..") or part[-1] in ". "
           or part.split(".")[0].upper() in reserved
           or any(c in '\\\\:<>"|?*' or ord(c) < 32 or ord(c) == 127 for c in part)
           for part in parts):
        raise PjpmError("registry archive contains an unsafe path")
    return parts


def replace_cached_package(staging, dest):
    """Keep the previous cache until the staged replacement is in place."""
    if not dest.exists():
        staging.rename(dest)
        return
    backup_dir = Path(tempfile.mkdtemp(prefix=".pjpm-backup-", dir=dest.parent))
    backup = backup_dir / "previous"
    try:
        dest.rename(backup)
        try:
            staging.rename(dest)
        except BaseException:
            # If restoration itself fails, leave the original in backup_dir
            # rather than deleting the only remaining copy.
            backup.rename(dest)
            raise
    except BaseException:
        if not backup.exists():
            backup_dir.rmdir()
        raise
    else:
        shutil.rmtree(backup_dir, ignore_errors=True)


def install_package(meta, expected_sha256=None):
    name = safe_name(meta["name"])
    version = safe_version(meta["version"])
    path = safe_registry_path(meta.get("path", name))
    dest = checked_cache_directory(name, version)
    commit = meta.get("commit")
    if commit is not None and not re.fullmatch(r"[0-9a-f]{40}", commit):
        raise PjpmError(f"{name}: expected an immutable commit SHA")
    repo = registry_repo()
    ref = commit if commit else "refs/heads/main"
    archive = http(f"https://codeload.github.com/{repo}/zip/{ref}", binary=True)
    digest = hashlib.sha256(archive).hexdigest()
    if expected_sha256 and digest != expected_sha256:
        raise PjpmError(f"integrity mismatch for {name}@{version}: source archive digest differs from lockfile")
    record = {"name": name, "version": version, "registry": REGISTRY,
              "commit": commit, "path": path, "sha256": digest}
    marker = dest / ".pjpm-source.json"
    if marker.is_symlink():
        raise PjpmError(f"unsafe installation marker: {marker}")
    if dest.exists() and marker.is_file():
        try:
            current = json.loads(marker.read_text(encoding="utf-8"))
            if current == record and cached_sources_present(dest):
                print(f"{name} {version} already installed")
                return record
        except (ValueError, OSError):
            pass

    # Extract into a temporary sibling. An incomplete extraction must not
    # remove a previously installed version.
    dest.parent.mkdir(parents=True, exist_ok=True)
    staging = Path(tempfile.mkdtemp(prefix=".pjpm-stage-", dir=dest.parent))
    try:
        with zipfile.ZipFile(io.BytesIO(archive)) as z:
            prefix = None
            source_parts = PurePosixPath(path).parts
            entries = z.infolist()
            if len(entries) > 20000 or sum(item.file_size for item in entries) > 512 * 1024 * 1024:
                raise PjpmError("registry archive exceeds safety limits")
            for item in entries:
                parts = checked_archive_parts(item.filename)
                if (item.external_attr >> 16) & 0o170000 == 0o120000:
                    raise PjpmError("registry archive contains a symbolic link")
                if prefix is None and len(parts) > len(source_parts) and tuple(parts[1:1+len(source_parts)]) == source_parts:
                    prefix = "/".join(parts[:1+len(source_parts)]) + "/"
            if prefix is None:
                raise PjpmError(f"package directory {path!r} not found at source {ref}")
            seen_files = set()
            for item in entries:
                if not item.filename.startswith(prefix):
                    continue
                rel = PurePosixPath(item.filename[len(prefix):])
                if not rel.parts:
                    continue
                target = (staging / Path(*rel.parts)).resolve()
                if staging.resolve() not in target.parents and target != staging.resolve():
                    raise PjpmError("archive path escapes install directory")
                if item.is_dir():
                    target.mkdir(parents=True, exist_ok=True)
                else:
                    target.parent.mkdir(parents=True, exist_ok=True)
                    key = rel.as_posix().casefold()
                    if key == ".pjpm-source.json":
                        raise PjpmError("registry archive contains a reserved installation marker")
                    if key in seen_files:
                        raise PjpmError("registry archive contains duplicate file paths")
                    seen_files.add(key)
                    with z.open(item) as source, target.open("xb") as output:
                        shutil.copyfileobj(source, output)
            if not seen_files:
                raise PjpmError("package archive contains no source files")
        with (staging / ".pjpm-source.json").open("x", encoding="utf-8") as marker_file:
            marker_file.write(json.dumps(record, indent=2) + "\n")
        replace_cached_package(staging, dest)
    except BaseException:
        shutil.rmtree(staging, ignore_errors=True)
        raise
    print(f"installed {name} {version} -> {dest}")
    return record

def command_for(adapter, entry=None, args=None):
    args=list(args or [])
    if adapter in ("python","python3"): return [shutil.which("python3") or sys.executable, *([entry] if entry else []), *args]
    if adapter in ("node","javascript","js"): return ["node", *([entry] if entry else []), *args]
    if adapter in ("payjar","pj"):
        executable = "./PJC" if Path("PJC").is_file() else "PJC"
        return [executable, *([entry] if entry else []), *args]
    if adapter in ("rust","cargo"): return ["cargo","run","--",*args]
    if adapter=="go": return ["go","run",*([entry] if entry else []),*args]
    if adapter in ("c","cpp","c++","cmake"): return ["cmake","--build","build","--",*args]
    if adapter in ("java","gradle"): return ["./gradlew","run",*args] if Path("gradlew").exists() else ["gradle","run",*args]
    raise PjpmError(f"no built-in adapter for {adapter!r}; use [build].adapter='custom' and an explicit [build].command array")

def run_vector(vector, cwd=Path("."), approved=False):
    if not isinstance(vector,list) or not vector or not all(isinstance(x,str) for x in vector):
        raise PjpmError("command must be a non-empty array of strings")
    exe=shutil.which(vector[0]) if not Path(vector[0]).is_absolute() else vector[0]
    if not exe: raise PjpmError(f"required tool not found: {vector[0]} (run pjpm doctor)")
    print("$ "+" ".join(vector))
    return subprocess.run([exe,*vector[1:]],cwd=cwd,check=False).returncode

PROJECT_LANGUAGES = ("payjar", "python", "javascript")
PROJECT_KINDS = ("executable", "library")


def project_template(name, language, kind):
    """Return a manifest and an optional source template without writing files."""
    safe_name(name)
    if language not in PROJECT_LANGUAGES or kind not in PROJECT_KINDS:
        raise PjpmError("unsupported project language or kind")
    if language == "payjar":
        if kind == "library":
            if not re.fullmatch(r"[A-Za-z_][A-Za-z0-9_]*", name):
                raise PjpmError("Payjar library names must be valid identifiers")
            entry = "init.pj"
            source = f"package {name};\n\nfunc hello() -> String {{ return \"Hello from {name}!\"; }}\n"
        else:
            entry = "main.pj"
            source = f'public class main(@self) {{\n    println("Hello from {name}!");\n}}\n'
        adapter = "payjar"
    elif language == "python":
        adapter = "python"
        entry = "src/main.py" if kind == "executable" else "src/library.py"
        source = f'print("Hello from {name}!")\n' if kind == "executable" else f'def hello():\n    return "Hello from {name}!"\n'
    else:
        adapter = "node"
        entry = "src/main.mjs" if kind == "executable" else "src/library.mjs"
        source = f'console.log("Hello from {name}!");\n' if kind == "executable" else f'export function hello() {{ return "Hello from {name}!"; }}\n'
    manifest = f"""[package]
name = {json.dumps(name)}
version = "0.1.0"
description = ""
kind = "{kind}"
language = "{language}"

"""
    if kind == "library":
        manifest += f'[lib]\nname = {json.dumps(name)}\npath = "{entry}"\n'
    else:
        manifest += f'[[bin]]\nname = {json.dumps(name)}\npath = "{entry}"\n'
    manifest += '\n[dependencies]\n\n[build]\nbackend = "interpreter"\n# debug = true  # Enable interpreter diagnostics for all profiles.\n\n[profile.dev]\ndebug = false\n\n[profile.release]\ndebug = false\n'
    return manifest, entry, source


def initialize_project(root, name, language, kind, scaffold=False):
    manifest, entry, source = project_template(name, language, kind)
    target = root / CONFIG
    if any((root / name).exists() or (root / name).is_symlink() for name in (CONFIG, MANIFEST, LEGACY)):
        raise PjpmError("a package manifest already exists; existing projects are not overwritten")
    source_path = root / entry
    if scaffold and (source_path.exists() or source_path.is_symlink()):
        raise PjpmError(f"source already exists: {entry}; use init without --scaffold")
    # Exclusive creation also rejects dangling links. Never truncate existing files.
    with target.open("x", encoding="utf-8", newline="\n") as stream:
        stream.write(manifest)
    if scaffold:
        try:
            if source_path.parent != root:
                if source_path.parent.is_symlink():
                    raise PjpmError("source directory is a symbolic link")
                source_path.parent.mkdir(exist_ok=True)
            with source_path.open("x", encoding="utf-8", newline="\n") as stream:
                stream.write(source)
        except Exception:
            target.unlink()
            raise
    print(f"created {CONFIG}" + (f" and {entry}" if scaffold else ""))


def cmd_init(args):
    initialize_project(Path.cwd(), safe_name(args.name or Path.cwd().name),
                       getattr(args, "language", "payjar"), getattr(args, "kind", "executable"),
                       getattr(args, "scaffold", False))


def cmd_create(args):
    name = safe_name(args.name)
    language, kind = getattr(args, "language", "payjar"), getattr(args, "kind", "executable")
    # Validate before creating a directory.
    project_template(name, language, kind)
    root = Path(name)
    try:
        root.mkdir()
    except FileExistsError as error:
        raise PjpmError(f"project directory already exists: {name}; use pjpm init inside it") from error
    try:
        initialize_project(root, name, language, kind, True)
    except Exception:
        shutil.rmtree(root, ignore_errors=True)
        raise
    print(f"created project ./{name}")


def resolve_graph(root_dependencies, locked=None):
    """Choose compatible releases with backtracking, then return dependencies first."""
    if not isinstance(root_dependencies, dict):
        raise PjpmError("dependencies must be a table")
    locked = locked or {}
    requirements = {safe_name(name): [str(constraint)] for name, constraint in root_dependencies.items()}
    cached = {}
    errors = []

    def candidates(name):
        if name not in cached:
            choices = registry_candidates(name)
            old = locked.get(name)
            if old:
                if old.get("registry") not in (None, REGISTRY):
                    raise PjpmError(f"{name}: lockfile registry differs from PJPM_REGISTRY")
                if old.get("commit"):
                    pinned = read_registry_manifest(name, old["commit"], old.get("path", name))
                    if pinned["version"] != old.get("version"):
                        raise PjpmError(f"{name}: locked version does not match pinned manifest")
                    choices = [pinned] + [x for x in choices if (x["version"], x.get("commit")) != (pinned["version"], pinned.get("commit"))]
                else:
                    choices.sort(key=lambda item: item["version"] != old.get("version"))
            cached[name] = choices
        return cached[name]

    def topological(selected):
        visiting, visited, ordered = [], set(), []

        def visit(name):
            if name in visiting:
                raise PjpmError("dependency cycle detected: " + " -> ".join(visiting + [name]))
            if name in visited:
                return
            visiting.append(name)
            for child in sorted(selected[name].get("dependencies", {})):
                visit(child)
            visiting.pop()
            visited.add(name)
            ordered.append(selected[name])

        for name in sorted(selected):
            visit(name)
        return ordered

    def solve(selected, needed):
        for name, meta in selected.items():
            if not all(version_ok(meta["version"], constraint) for constraint in needed.get(name, [])):
                errors.append(f"dependency conflict for {name}: selected {meta['version']} violates a constraint")
                return None
        remaining = sorted(name for name in needed if name not in selected)
        if not remaining:
            try:
                return topological(selected)
            except PjpmError as e:
                errors.append(str(e))
                return None
        name = remaining[0]
        for meta in candidates(name):
            if not all(version_ok(meta["version"], req) for req in needed[name]):
                continue
            child_needs = {n: list(reqs) for n, reqs in needed.items()}
            for child, requirement in sorted(meta.get("dependencies", {}).items()):
                child_needs.setdefault(safe_name(child), []).append(str(requirement))
            result = solve({**selected, name: meta}, child_needs)
            if result is not None:
                return result
        errors.append(f"{name}: no compatible release satisfies {', '.join(needed[name])}")
        return None

    solution = solve({}, requirements)
    if solution is None:
        raise PjpmError("; ".join(dict.fromkeys(errors[-6:])) if errors else "unable to resolve dependencies")
    return solution

def locked_records():
    records = read_lock().get("packages", [])
    result = {}
    for item in records:
        if not isinstance(item, dict):
            raise PjpmError("invalid package record in lockfile")
        name, version = item.get("name"), item.get("version")
        if not isinstance(name, str) or not isinstance(version, str):
            raise PjpmError("invalid locked name or version")
        safe_name(name)
        safe_version(version)
        if name in result:
            raise PjpmError(f"duplicate locked package: {name}")
        if item.get("registry") not in (None, REGISTRY):
            raise PjpmError(f"{name}: lockfile registry differs from PJPM_REGISTRY")
        result[name] = item
    return result


def install_graph(roots, locked):
    """Resolve first, preserve pinned digests, and only then install sources."""
    graph = resolve_graph(roots, locked=locked)
    records = []
    for meta in graph:
        name = meta["name"]
        old = locked.get(name, {})
        expected = None
        if old.get("version") == meta["version"]:
            if old.get("commit") != meta.get("commit") or old.get("path", name) != meta.get("path", name):
                raise PjpmError(f"{name}: release source changed since locking; run pjpm update to choose a new release")
            expected = old.get("sha256")
        records.append(install_package(meta, expected_sha256=expected))
    return records


def change_dependency(name, constraint, approve_build=False):
    manifest = load_manifest()
    path = Path(CONFIG) if manifest["format"] == "config" else Path(MANIFEST)
    if not path.is_file() or path.is_symlink():
        raise PjpmError("pjpm requires a v2 project manifest; run pjpm init first")
    if manifest["format"] not in ("v2", "config"):
        raise PjpmError("pjpm requires a project config.toml or legacy v2 manifest; run pjpm init first")
    if constraint is None and name not in manifest["dependencies"]:
        raise PjpmError(f"{name} is not a dependency in {MANIFEST}")
    # Preserve the original bytes (including CRLF) if committing the lock fails.
    old_text = path.read_bytes().decode("utf-8")
    new_text = edit_dependency(old_text, name, constraint)
    roots = remote_dependencies(project_dependencies(tomllib.loads(new_text)["dependencies"]))
    # Keep unrelated locked releases and preserve a removed package if another
    # dependency still needs it. Never delete an entire cache directory here.
    records = install_graph(roots, locked_records())
    atomic_write(path, new_text)
    try:
        lock_write(records, replace_all=True, requirements=roots)
    except Exception:
        atomic_write(path, old_text)
        raise
    build_dependencies(records, approve_build, foreign_approved=constraint is not None)


# Foreign dependencies are managed by their own package managers, not by the
# Payjar source registry's SemVer solver. Keep a project declaration and an
# installed import index separate from the existing native lockfile.
FOREIGN_MANIFEST = Path("pjforeign.json")
FOREIGN_INDEX = Path(".pjpm/foreign.json")
FOREIGN_ROOT = Path(".pjpm/foreign")
FOREIGN_LANGUAGES = {"python", "javascript", "lua"}
FOREIGN_PREFIXES = {"python": "python", "pypi": "python",
                    "npm": "javascript", "node": "javascript",
                    "javascript": "javascript", "lua": "lua", "luarocks": "lua"}


def foreign_name(name, language):
    if language == "javascript" and isinstance(name, str) and re.fullmatch(r"@[a-z0-9][a-z0-9._-]*/[a-z0-9][a-z0-9._-]*", name):
        return name
    return safe_name(name)


def read_foreign(path=FOREIGN_MANIFEST):
    if path.is_symlink() or path.parent.is_symlink():
        raise PjpmError(f"unsafe foreign metadata path: {path}")
    if not path.is_file():
        return {}
    data = json.loads(path.read_text(encoding="utf-8"))
    if not isinstance(data, dict):
        raise PjpmError(f"invalid {path}: expected an object")
    for alias, record in data.items():
        if not re.fullmatch(r"[A-Za-z_][A-Za-z0-9_]*", alias):
            raise PjpmError(f"invalid foreign import alias: {alias!r}")
        if not isinstance(record, dict) or record.get("language") not in FOREIGN_LANGUAGES:
            raise PjpmError(f"{alias}: unsupported foreign language")
        foreign_name(record.get("name"), record["language"])
        if record.get("version") is not None:
            safe_version(record["version"])
        module = record.get("module")
        if module is not None and (not isinstance(module, str) or not re.fullmatch(r"[A-Za-z0-9_@.-]+(?:/[A-Za-z0-9_@.-]+)*", module)
                                   or any(part in (".", "..") for part in module.split("/"))):
            raise PjpmError(f"{alias}: invalid module name")
    return data


def write_foreign(path, records):
    path.parent.mkdir(parents=True, exist_ok=True)
    atomic_write(path, json.dumps(records, indent=2, sort_keys=True) + "\n")

def tool_required(executable, instruction):
    found = shutil.which(executable)
    if not found:
        raise PjpmError(f"required runtime/tool not found: {executable}; {instruction}")
    return found


def run_foreign(vector, instruction, cwd=None):
    vector = [tool_required(vector[0], instruction), *vector[1:]]
    if subprocess.run(vector, check=False, cwd=cwd).returncode:
        raise PjpmError(f"foreign package installation failed using {vector[0]}")


def lua_rocks_command():
    lua = tool_required(os.environ.get("PAYJAR_LUA", "lua"), "install Lua 5.3+")
    try:
        version = subprocess.check_output([lua, "-e", "io.write(_VERSION)"], text=True, timeout=10).strip()
    except (subprocess.SubprocessError, OSError) as exc:
        raise PjpmError(f"unable to inspect Lua runtime: {exc}") from exc
    if version not in ("Lua 5.3", "Lua 5.4"):
        raise PjpmError(f"{version}: runtime bridge requires Lua 5.3 or 5.4")
    return ["luarocks", "--lua-version=" + version.split()[1]]


def discover_foreign(name):
    """Use actual registry metadata; never guess a language from a name."""
    safe_name(name)
    quoted = urllib.parse.quote(name, safe="")
    matches = []
    for language, url in (("python", f"https://pypi.org/pypi/{quoted}/json"),
                          ("javascript", f"https://registry.npmjs.org/{quoted}/latest")):
        raw = http(url, missing_ok=True)
        if raw is not None:
            data = json.loads(raw)
            info = data.get("info", {}) if language == "python" else data
            if info.get("name") and info.get("version"):
                matches.append(language)
    if shutil.which("luarocks") and not matches:
        result = subprocess.run(["luarocks", "search", "--porcelain", name],
                                capture_output=True, text=True, timeout=60, check=False)
        if result.returncode == 0 and any(line.split()[:1] == [name] for line in result.stdout.splitlines()):
            matches.append("lua")
    if len(matches) > 1:
        raise PjpmError(f"{name} exists in multiple registries; use python:{name}, npm:{name} or lua:{name}")
    if not matches:
        raise PjpmError(f"no package metadata found for {name}; use lua:{name} with LuaRocks or an explicit registry prefix")
    return matches[0]


def foreign_spec(spec, language=None):
    if ":" in spec:
        prefix, spec = spec.split(":", 1)
        if prefix not in FOREIGN_PREFIXES:
            raise PjpmError(f"unknown foreign registry: {prefix}")
        language = FOREIGN_PREFIXES[prefix]
    if "@" in spec[1:]:
        name, version = spec.rsplit("@", 1)
        version = safe_version(version)
    else:
        name, version = spec, None
    language = language or discover_foreign(name)
    return foreign_name(name, language), language, version


def python_import_metadata(root, name):
    from importlib.metadata import distributions
    normalized = lambda value: re.sub(r"[-_.]+", "-", value).lower()
    for dist in distributions(path=[str(root)]):
        if normalized(dist.metadata.get("Name", "")) != normalized(name):
            continue
        top = (dist.read_text("top_level.txt") or "").split()
        if not top:
            for file in dist.files or []:
                parts = file.parts
                if len(parts) == 1 and parts[0].endswith(".py"):
                    top.append(parts[0][:-3])
                elif len(parts) >= 2 and parts[1] == "__init__.py":
                    top.append(parts[0])
        return dist.version, sorted(set(t for t in top if t.isidentifier()))
    raise PjpmError(f"pip installed no distribution metadata for {name}")


def install_foreign(records):
    # Rebuild the runtime trees together, so removing one dependency does not
    # accidentally delete a dependency shared by another package.
    project = Path.cwd().resolve()
    for path in (Path(".pjpm"), FOREIGN_ROOT, FOREIGN_INDEX, FOREIGN_MANIFEST):
        if path.is_symlink() or (path.exists() and not path.resolve().is_relative_to(project)):
            raise PjpmError(f"unsafe foreign installation path: {path}")
    FOREIGN_ROOT.parent.mkdir(parents=True, exist_ok=True)
    stage = Path(tempfile.mkdtemp(prefix=".foreign-stage-", dir=FOREIGN_ROOT.parent))
    installed = {alias: dict(record) for alias, record in records.items()}
    backup = stage.with_name(stage.name + "-old")
    try:
        for language in sorted(FOREIGN_LANGUAGES):
            selected = {alias: r for alias, r in installed.items() if r["language"] == language}
            if not selected:
                continue
            root = (stage / language).resolve()
            root.mkdir()
            if language == "python":
                python = os.environ.get("PAYJAR_PYTHON", sys.executable)
                requirements = [r["name"] + ("==" + r["version"] if r.get("version") else "") for r in selected.values()]
                run_foreign([python, "-m", "pip", "install", "--target", str(root), *requirements],
                            "install Python 3.11+ with pip")
                for r in selected.values():
                    version, modules = python_import_metadata(root, r["name"])
                    r["version"] = version
                    if not r.get("module"):
                        expected = r["name"].replace("-", "_").replace(".", "_")
                        if expected in modules or not modules:
                            r["module"] = expected
                        elif len(modules) == 1:
                            r["module"] = modules[0]
                        else:
                            raise PjpmError(f"{r['name']} exports multiple modules; use --module NAME")
            elif language == "javascript":
                tool_required(os.environ.get("PAYJAR_NODE", "node"), "install Node.js")
                (root / "package.json").write_text('{"private":true}', encoding="utf-8")
                requirements = [r["name"] + ("@" + r["version"] if r.get("version") else "") for r in selected.values()]
                run_foreign(["npm", "install", "--prefix", str(root), "--save-exact", *requirements],
                            "install Node.js with npm")
                for r in selected.values():
                    pkg = json.loads((root / "node_modules" / r["name"] / "package.json").read_text(encoding="utf-8"))
                    r["version"] = safe_version(pkg["version"])
                    r["module"] = r.get("module") or pkg["name"]
            else:
                tool_required(os.environ.get("PAYJAR_LUA", "lua"), "install Lua 5.3+")
                run_foreign([*lua_rocks_command(), "--tree", str(root), "install", "dkjson"], "install LuaRocks")
                for r in selected.values():
                    run_foreign([*lua_rocks_command(), "--tree", str(root), "install", r["name"],
                                 *([r["version"]] if r.get("version") else [])], "install LuaRocks")
                    r["module"] = r.get("module") or r["name"]
                    # LuaRocks keeps installed versions in its rock manifest tree.
                    if not r.get("version"):
                        versions = sorted(p.name for p in (root / "lib/luarocks").glob("rocks-*/*/*")
                                          if p.parent.name == r["name"] and p.is_dir())
                        if len(versions) == 1:
                            r["version"] = safe_version(versions[0])
        if FOREIGN_ROOT.exists():
            FOREIGN_ROOT.rename(backup)
        try:
            stage.rename(FOREIGN_ROOT)
            write_foreign(FOREIGN_INDEX, installed)
        except Exception:
            if FOREIGN_ROOT.exists():
                shutil.rmtree(FOREIGN_ROOT)
            if backup.exists():
                backup.rename(FOREIGN_ROOT)
            raise
        shutil.rmtree(backup, ignore_errors=True)
        return installed
    finally:
        shutil.rmtree(stage, ignore_errors=True)


def foreign_ready():
    records = read_foreign()
    cached = read_foreign(FOREIGN_INDEX)
    if cached != records:
        return False
    if FOREIGN_ROOT.is_symlink():
        return False
    return all((FOREIGN_ROOT / r["language"]).is_dir() and
               not (FOREIGN_ROOT / r["language"]).is_symlink()
               for r in records.values())


def require_foreign_ready():
    if not foreign_ready():
        raise PjpmError("foreign dependency cache is incomplete; run pjpm install explicitly (package managers may execute build code)")


def sync_foreign(force=False):
    if not FOREIGN_MANIFEST.exists():
        return
    records = read_foreign()
    if force or not foreign_ready():
        write_foreign(FOREIGN_MANIFEST, install_foreign(records))

def add_foreign(args, language=None):
    name, language, version = foreign_spec(args.package, language)
    alias = getattr(args, "alias", None) or name.rsplit("/", 1)[-1].replace("-", "_").replace(".", "_")
    if not re.fullmatch(r"[A-Za-z_][A-Za-z0-9_]*", alias):
        raise PjpmError("use --as NAME to set a valid Payjar identifier")
    module = getattr(args, "module", None)
    if module and (not re.fullmatch(r"[A-Za-z0-9_@.-]+(?:/[A-Za-z0-9_@.-]+)*", module)
                   or any(part in (".", "..") for part in module.split("/"))):
        raise PjpmError("invalid module name")
    records = read_foreign()
    records[alias] = {"name": name, "language": language, "version": version, "module": module}
    write_foreign(FOREIGN_MANIFEST, install_foreign(records))
    print(f'installed foreign package {name} [{language}], import "{language}:{alias}" as {alias};')



def cmd_add(args):
    if not any(Path(filename).exists() for filename in (CONFIG, MANIFEST, LEGACY, "init.pj")):
        raise PjpmError(
            "pjpm add needs a project manifest in the current directory. "
            "Create a separate project directory, run 'pjpm init' there, "
            f"then run 'pjpm add {args.package}'."
        )
    manifest = load_manifest()
    if manifest["format"] not in ("v2", "config"):
        raise PjpmError("pjpm add requires a project config.toml or v2 manifest; run pjpm init")
    if ":" in args.package:
        return add_foreign(args)
    name, constraint = parse_spec(args.package)
    try:
        change_dependency(name, constraint, getattr(args, "approve_build", False))
    except PjpmError as error:
        # Never route a missing transitive package or registry transport error
        # to an unrelated foreign package manager.
        if f"package {name!r} has no manifest or init.pj" not in str(error):
            raise
        return add_foreign(args)
    print(f"added {name}@{constraint}")

def lock_write(new_records, replace_all=False, requirements=None):
    p = Path(LOCK)
    current = {}
    if not replace_all and p.exists():
        current = {item["name"]: item for item in read_lock().get("packages", [])}
    for record in new_records:
        current[record["name"]] = record
    result = {"lock_version": 1, "packages": [current[key] for key in sorted(current)]}
    if requirements is not None:
        result["project_dependencies"] = requirements
    atomic_write(p, json.dumps(result, indent=2) + "\n")


def cmd_install(args):
    roots = remote_dependencies(project_dependencies())
    if getattr(args, "offline", False):
        return verify_offline(roots, args)
    runtime_sync = getattr(args, "_runtime_sync", False)
    if not runtime_sync:
        sync_foreign(force=True)
    records = install_graph(roots, locked_records())
    lock_write(records, replace_all=True, requirements=roots)
    build_dependencies(records, getattr(args, "approve_build", False), foreign_approved=not runtime_sync)
    print(f"installed {len(records)} package(s), including transitive dependencies")


def prepare_registry_bridge(root, manifest):
    """Provision a registry package that declares a supported foreign language."""
    if (root / "init.pj").is_file():
        return
    language = FOREIGN_PREFIXES.get(manifest["language"], manifest["language"])
    if language not in FOREIGN_LANGUAGES:
        return
    project = Path.cwd().resolve()
    root = root.resolve()
    if not root.is_relative_to(project / ".pjpm/packages"):
        raise PjpmError("registry runtime directory escapes package cache")
    marker = root / ".pjpm-bridge.json"
    dest = root / ".pjpm-runtime"
    if marker.is_symlink() or dest.is_symlink():
        raise PjpmError(f"unsafe registry runtime path: {root}")
    if marker.is_file() and dest.is_dir():
        return
    module = manifest["runtime"].get("module") or manifest["raw"].get("runtime", {}).get("module")
    stage = Path(tempfile.mkdtemp(prefix=".runtime-", dir=root.parent)).resolve()
    try:
        if language == "python":
            if (root / "pyproject.toml").is_file() or (root / "setup.py").is_file():
                run_foreign([os.environ.get("PAYJAR_PYTHON", sys.executable), "-m", "pip",
                             "install", "--target", str(stage), str(root)], "install Python with pip")
                if not module:
                    _, modules = python_import_metadata(stage, manifest["name"])
                    expected = manifest["name"].replace("-", "_").replace(".", "_")
                    if expected in modules or not modules:
                        module = expected
                    elif len(modules) == 1:
                        module = modules[0]
                    else:
                        raise PjpmError(f"{manifest['name']}: set [runtime].module in package metadata")
            else:
                raise PjpmError(f"{manifest['name']}: Python package needs pyproject.toml or setup.py")
        elif language == "javascript":
            pkg = json.loads((root / "package.json").read_text(encoding="utf-8"))
            module = module or pkg["name"]
            tool_required(os.environ.get("PAYJAR_NODE", "node"), "install Node.js")
            (stage / "package.json").write_text('{"private":true}', encoding="utf-8")
            run_foreign(["npm", "install", "--prefix", str(stage), str(root)], "install Node.js with npm")
        else:
            tool_required(os.environ.get("PAYJAR_LUA", "lua"), "install Lua 5.3+")
            rockspecs = sorted(root.glob("*.rockspec"))
            if len(rockspecs) != 1:
                raise PjpmError(f"{manifest['name']}: expected exactly one LuaRocks rockspec")
            run_foreign([*lua_rocks_command(), "--tree", str(stage), "install", "dkjson"], "install LuaRocks")
            run_foreign([*lua_rocks_command(), "--tree", str(stage), "make", str(rockspecs[0])], "install LuaRocks", cwd=root)
            module = module or manifest["name"]
        if not isinstance(module, str) or not re.fullmatch(r"[A-Za-z0-9_@.-]+(?:/[A-Za-z0-9_@.-]+)*", module):
            raise PjpmError("invalid [runtime].module")
        if dest.exists():
            shutil.rmtree(dest)
        stage.rename(dest)
        write_foreign(marker, {"language": language, "module": module})
    finally:
        shutil.rmtree(stage, ignore_errors=True)


def prepare_native_bridge(root, manifest, approved):
    """Build an explicitly approved Rust cdylib implementing payjar_call_v1."""
    root = root.resolve()
    marker = root / ".pjpm-bridge.json"
    dest = root / ".pjpm-runtime"
    name = manifest["runtime"].get("library")
    if not isinstance(name, str) or not re.fullmatch(r"[A-Za-z_][A-Za-z0-9_]*", name):
        raise PjpmError("native runtime requires [runtime].library (Cargo library name)")
    filename = (name + ".dll" if sys.platform == "win32" else
                "lib" + name + (".dylib" if sys.platform == "darwin" else ".so"))
    if marker.is_symlink() or dest.is_symlink() or (dest / filename).is_symlink():
        raise PjpmError(f"unsafe native runtime path: {root}")
    record = {"language": "rust", "module": name}
    if marker.is_file() and (dest / filename).is_file():
        try:
            if json.loads(marker.read_text(encoding="utf-8")) == record:
                return
        except (ValueError, OSError):
            pass
    if not approved:
        raise PjpmError(f"{manifest['name']}: native runtime not prepared; run pjpm install --approve-build")
    if manifest["build"].get("adapter", "cargo") not in ("cargo", "rust"):
        raise PjpmError("native Rust runtime requires the Cargo build adapter")
    stage = Path(tempfile.mkdtemp(prefix=".native-runtime-", dir=root.parent)).resolve()
    try:
        # Use a private target directory, not arbitrary package-supplied output paths.
        target = stage / "build"
        code = run_vector(["cargo", "build", "--release", "--lib", "--target-dir", str(target)], cwd=root)
        if code:
            raise PjpmError(f"{manifest['name']}: Cargo build failed with exit code {code}")
        lib = target / "release" / filename
        if not lib.is_file() or lib.is_symlink() or not lib.resolve().is_relative_to(target):
            raise PjpmError(f"{manifest['name']}: missing host cdylib {filename}; check Cargo crate-type and target")
        runtime = stage / "runtime"
        runtime.mkdir()
        shutil.copy2(lib, runtime / filename)
        if dest.exists():
            shutil.rmtree(dest)
        runtime.rename(dest)
        write_foreign(marker, record)
    finally:
        shutil.rmtree(stage, ignore_errors=True)


def build_dependencies(records, approved=False, foreign_approved=False):
    """Only explicit installation commands may execute foreign package builds."""
    if not approved and not foreign_approved:
        return
    for record in records:
        root = checked_cache_directory(safe_name(record["name"]), safe_version(record["version"]))
        if (root / "init.pj").is_file() and not approved:
            continue
        manifest = load_manifest(root)
        if (manifest["language"] == "rust" and manifest["runtime"].get("adapter") == "native"
                and not (root / "init.pj").is_file()):
            prepare_native_bridge(root, manifest, approved)
            continue
        if foreign_approved or approved:
            prepare_registry_bridge(root, manifest)
        if manifest["language"] != "rust" or not approved:
            continue
        build = manifest["build"]
        if build.get("adapter", "cargo") not in ("cargo", "rust"):
            raise PjpmError(f"{record['name']}: unsupported Rust build adapter")
        args = build.get("args", ["build", "--release"])
        if not isinstance(args, list) or not args or args[0] != "build" or not all(isinstance(x, str) for x in args):
            raise PjpmError(f"{record['name']}: expected Cargo build arguments")
        code = run_vector(["cargo", *args], cwd=root)
        if code:
            raise PjpmError(f"{record['name']}: Cargo build failed with exit code {code}")


def cmd_sync(args):
    """Sync native sources; never implicitly execute foreign package builds."""
    require_foreign_ready()
    roots = remote_dependencies(project_dependencies())
    if getattr(args, "offline", False):
        return verify_offline(roots, args)
    if not roots:
        if Path(LOCK).is_file() and read_lock().get("packages"):
            lock_write([], replace_all=True, requirements={})
        return
    if not packages_ready(roots):
        runtime_args = argparse.Namespace(**vars(args))
        runtime_args._runtime_sync = True
        cmd_install(runtime_args)
    else:
        build_dependencies(read_lock().get("packages", []), getattr(args, "approve_build", False))


def cmd_update(args):
    foreign = read_foreign()
    if args.package in foreign:
        foreign[args.package]["version"] = None
        write_foreign(FOREIGN_MANIFEST, install_foreign(foreign))
        return
    if not args.package and foreign:
        for record in foreign.values():
            record["version"] = None
        write_foreign(FOREIGN_MANIFEST, install_foreign(foreign))
    roots = remote_dependencies(project_dependencies())
    locked = {}
    if args.package:
        name = safe_name(args.package)
        if name not in roots:
            raise PjpmError(f"{name} is not a registry dependency")
        locked = locked_records()
        locked.pop(name, None)
    records = install_graph(roots, locked)
    lock_write(records, replace_all=True, requirements=roots)
    build_dependencies(records, getattr(args, "approve_build", False), foreign_approved=True)
    print(f"updated {len(records)} package(s)")


def cmd_remove(args):
    name = safe_name(args.package)
    foreign = read_foreign()
    if name in foreign:
        del foreign[name]
        write_foreign(FOREIGN_MANIFEST, install_foreign(foreign))
        print(f"removed foreign package {name}")
        return
    change_dependency(name, None)
    print(f"removed {name} from project dependencies; cached sources retained")


def offline_status():
    declarations = project_dependencies()
    remote, local = dependency_graph_inputs(declarations)
    lock = read_lock()
    records = lock.get("packages", [])
    ready = (packages_ready(remote) if remote else not records) and foreign_ready()
    return {
        "project": Path.cwd().name,
        "ready": ready,
        "declared": dict(sorted(declarations.items())),
        "local": sorted(local),
        "locked": records,
        "foreign": read_foreign(),
    }


def verify_offline(roots, args):
    if getattr(args, "approve_build", False):
        raise PjpmError("--offline cannot be combined with --approve-build")
    state = offline_status()
    if not state["ready"]:
        raise PjpmError("offline cache or lock is incomplete; run pjpm sync online first")
    print(f"offline: {len(state['locked'])} locked package(s) ready; no network or builds")


def cmd_status(args):
    state = offline_status()
    if args.json:
        print(json.dumps(state, indent=2))
    else:
        print(f"Project: {state['project']}")
        print("Dependencies: " + ("ready (offline)" if state["ready"] else "sync required"))
        for name, constraint in state["declared"].items():
            rendered = constraint.get("path") if isinstance(constraint, dict) else constraint
            print(f"  {name}  {rendered}" + (" (local)" if name in state["local"] else ""))
        print(f"Locked packages: {len(state['locked'])}")
        print(f"Foreign packages: {len(state['foreign'])}")
    if args.check and not state["ready"]:
        raise PjpmError("dependency state is not ready")


def cmd_list(args):
    base=Path(".pjpm/packages")
    foreign = read_foreign(FOREIGN_INDEX)
    for alias, record in sorted(foreign.items()):
        print(f"{alias} {record.get('version') or 'unversioned'} [{record['language']}]")
    if not base.exists():
        if not foreign: print("No packages installed.")
        return
    for p in sorted(base.glob("*/*")):
        if p.is_dir(): print(f"{p.parent.name} {p.name}")

def cmd_search(args):
    """Search package names, optionally filtering by a version constraint."""
    query, constraint = args.query.rsplit("@", 1) if "@" in args.query else (args.query, "*")
    if not query.strip() or not constraint.strip():
        raise PjpmError("search expects a package keyword or name@version (for example Geometry@1.0)")
    found = False
    for name in registry_dirs():
        if query.lower() not in name.lower():
            continue
        try:
            for meta in registry_candidates(name):
                if version_ok(meta["version"], constraint):
                    print(f'{meta["name"]} {meta["version"]} [{meta["language"]}]')
                    found = True
        except PjpmError as exc:
            print(f"pjpm: warning: cannot inspect {name}: {exc}", file=sys.stderr)
    if not found:
        print("No matching package versions found.")


def cmd_info(args):
    name, constraint = parse_spec(args.package)
    choices = registry_candidates(name)
    selected = next((meta for meta in choices if version_ok(meta["version"], constraint)), None)
    if selected is None:
        raise PjpmError(f"{name}: no version satisfies {constraint!r}; available: {', '.join(x['version'] for x in choices)}")
    print(json.dumps({**selected, "available_versions": [x["version"] for x in choices]}, indent=2))


def cmd_build(args):
    m=load_manifest(); b=m["build"]; adapter=b.get("adapter",m["language"])
    if adapter in ("payjar", "pj"):
        vector=[shutil.which("PJC") or shutil.which("Payjar") or "PJC", "build"]
    elif adapter=="custom":
        vector=b.get("command")
    elif adapter in ("cargo", "rust"):
        vector=["cargo", *b.get("args", ["build", "--release"])]
    else:
        vector=command_for(adapter,args=b.get("args",[]))
    if not args.approve_build:
        answer=input("This runs the package build command. Continue? [y/N] ").strip().lower()
        if answer not in ("y","yes"): print("cancelled"); return
    code=run_vector(vector)
    if code: raise PjpmError(f"build failed with exit code {code}")

def cmd_run(args):
    m=load_manifest(); r=m["runtime"]; adapter=r.get("adapter",m["language"]); entry=r.get("entry")
    if adapter in ("payjar", "pj"):
        executable = shutil.which("PJC") or shutil.which("Payjar") or "PJC"
        vector = [executable, "run", *args.args]
    elif adapter=="custom": vector=r.get("command")
    else: vector=command_for(adapter,entry,args.args)
    code=run_vector(vector)
    if code: raise PjpmError(f"program exited with code {code}")

def cmd_doctor(args):
    for tool in ("python3","node","npm","lua","luarocks","cargo","go","java","cmake","PJC"):
        print(f"{tool}: {shutil.which(tool) or 'not found'}")
    print(f"Python: {sys.version.split()[0]} (pjpm requires 3.11+)")

def cmd_pack(args):
    m=load_manifest(); out=Path(f'{m["name"]}-{m["version"]}.zip')
    with zipfile.ZipFile(out,"w",zipfile.ZIP_DEFLATED) as z:
        for p in sorted(Path(".").rglob("*")):
            if not p.is_file() or any(x in (".git",".pjpm","target","node_modules","__pycache__") for x in p.parts): continue
            z.write(p,p.as_posix())
    digest=hashlib.sha256(out.read_bytes()).hexdigest()
    print(f"created {out} sha256:{digest}")

# The bundle is a source snapshot, not an installer or executable archive.
WORKSPACE_MAX_FILES = 512
WORKSPACE_MAX_BYTES = 8 * 1024 * 1024
WORKSPACE_MAX_SOURCE = 1024 * 1024
WORKSPACE_SKIP = {".git", ".pjpm", "target", "node_modules", "__pycache__", "dist", "build"}


def workspace_path(value):
    if not isinstance(value, str) or not value or "\\" in value or ":" in value:
        raise PjpmError(f"invalid workspace path: {value!r}")
    if any(ord(c) < 32 or ord(c) == 127 for c in value) or any(
        part in ("", ".", "..") for part in value.split("/")
    ):
        raise PjpmError(f"invalid workspace path: {value!r}")
    return value


def workspace_sources(root):
    """Enumerate regular .pj files, without following symbolic links."""
    for directory, dirs, names in os.walk(root, followlinks=False):
        folder = Path(directory)
        dirs[:] = sorted(name for name in dirs
                         if not name.startswith(".") and name not in WORKSPACE_SKIP
                         and not (folder / name).is_symlink())
        for name in sorted(names):
            if name.startswith(".") or not name.endswith(".pj"):
                continue
            source = folder / name
            if source.is_symlink() or not source.is_file():
                raise PjpmError(f"not a regular Payjar source file: {source}")
            yield workspace_path(source.relative_to(root).as_posix()), source


def locked_workspace_packages(root, lock):
    """Select exact installed versions. Never invoke a package adapter."""
    records = lock.get("packages", [])
    if not records:
        return
    if lock.get("lock_version") != 1:
        raise PjpmError("unsupported pjpm.lock version; run pjpm sync")
    seen = set()
    for record in records:
        if not isinstance(record, dict):
            raise PjpmError("invalid package record in pjpm.lock")
        name, version = record.get("name"), record.get("version")
        if not isinstance(name, str) or not isinstance(version, str):
            raise PjpmError("locked package needs a name and version")
        safe_name(name)
        safe_version(version)
        if name in seen:
            raise PjpmError(f"duplicate locked package: {name}")
        seen.add(name)
        # Match native local-package priority.
        if (root / name / "init.pj").is_file() and not (root / name).is_symlink():
            continue
        if not re.fullmatch(r"[A-Za-z_][A-Za-z0-9_]*", name):
            raise PjpmError(f"{name}: portable import requires an identifier package name")
        installed = root / ".pjpm" / "packages" / name / version
        for parent in (root / ".pjpm", root / ".pjpm/packages", installed.parent, installed):
            if parent.is_symlink():
                raise PjpmError(f"unsafe package cache directory: {parent}")
        marker = installed / ".pjpm-source.json"
        if marker.is_symlink() or not marker.is_file():
            raise PjpmError(f"{name}@{version}: missing source marker; run pjpm sync")
        if json.loads(marker.read_text(encoding="utf-8")) != record:
            raise PjpmError(f"{name}@{version}: source marker differs from lock; run pjpm sync")
        for manifest_file in (CONFIG, MANIFEST, LEGACY, "init.pj"):
            if (installed / manifest_file).is_symlink():
                raise PjpmError(f"{name}: unsafe linked package manifest or entry")
        manifest = load_manifest(installed)
        if manifest["language"] != "payjar":
            raise PjpmError(f"{name}@{version}: {manifest['language']} requires a runtime adapter; cannot export as Payjar source")
        if manifest["format"] in ("v2", "config") and (manifest["name"] != name or manifest["version"] != version):
            raise PjpmError(f"{name}@{version}: installed manifest does not match lock")
        library_entry(installed, manifest)
        yield name, installed


def export_workspace(entry):
    """Export project and locked Payjar sources using the IDE's workspace shape."""
    entry = workspace_path(entry)
    root = Path.cwd()
    files = {}
    origins = {}
    total = 0

    def add(path, source):
        nonlocal total
        if path in files:
            if origins[path] == source.resolve():
                return
            raise PjpmError(f"workspace path collision: {path}")
        if len(files) >= WORKSPACE_MAX_FILES:
            raise PjpmError("workspace exceeds 512 source files")
        with source.open("rb") as stream:
            raw = stream.read(WORKSPACE_MAX_SOURCE + 1)
        if len(raw) > WORKSPACE_MAX_SOURCE:
            raise PjpmError(f"workspace source exceeds 1 MiB: {path}")
        total += len(raw)
        if total > WORKSPACE_MAX_BYTES:
            raise PjpmError("workspace exceeds 8 MiB of source")
        files[path] = raw.decode("utf-8")
        origins[path] = source.resolve()

    for path, source in workspace_sources(root):
        add(path, source)
    if entry not in files:
        raise PjpmError(f"entry is not a regular project .pj source: {entry}")
    lock = read_lock()
    if any((root / filename).is_file() for filename in (MANIFEST, LEGACY, "config.toml", "init.pj")):
        requirements = remote_dependencies(project_dependencies())
        if requirements and not packages_ready(requirements):
            raise PjpmError("locked dependencies are not ready; run pjpm sync explicitly first")
    declared = project_dependencies() if (root / CONFIG).is_file() else {}
    _, local = dependency_graph_inputs(declared)
    def add_library(name, installed):
        if not re.fullmatch(r"[A-Za-z_][A-Za-z0-9_]*", name):
            raise PjpmError(f"{name}: portable import requires an identifier package name")
        manifest = load_manifest(installed)
        library = library_entry(installed, manifest)
        for path, source in workspace_sources(installed):
            add(f"{name}/{path}", source)
        add(f"{name}/init.pj", library)

    for name, installed in sorted(local.items()):
        add_library(name, installed)
    if (root / CONFIG).is_file():
        config = tomllib.loads((root / CONFIG).read_text(encoding="utf-8"))
        if isinstance(config.get("lib"), dict):
            name = safe_name(config["lib"].get("name", ""))
            add(f"{name}/init.pj", library_entry(root, {"lib": config["lib"]}))
    for name, installed in locked_workspace_packages(root, lock):
        if name in local:
            raise PjpmError(f"{name}: local and registry sources conflict")
        add_library(name, installed)
    return {"schema": 1, "name": root.name, "entry": entry, "files": dict(sorted(files.items()))}


def cmd_export_workspace(args):
    bundle = export_workspace(args.entry)
    output = Path(args.output)
    # Exclusive creation avoids overwriting existing project files or symlinks.
    with output.open("x", encoding="utf-8", newline="\n") as stream:
        json.dump(bundle, stream, ensure_ascii=False, indent=2)
        stream.write("\n")
    print(f"exported {len(bundle['files'])} Payjar source files -> {output}")


def make_parser():
    ap = argparse.ArgumentParser(
        prog="pjpm", description="Payjar package manager — projects, dependencies and portable workspaces",
        epilog="Use pjpm COMMAND --help for examples and options.",
    )
    ap.add_argument("--version", action="version", version=f"pjpm {VERSION}")
    sub = ap.add_subparsers(dest="cmd", metavar="COMMAND")

    def command(name, handler, help_text, **kwargs):
        parser = sub.add_parser(name, help=help_text, description=help_text, **kwargs)
        parser.set_defaults(fn=handler)
        return parser

    def project_options(parser):
        parser.add_argument("--language", choices=PROJECT_LANGUAGES, default="payjar", help="Project language (default: payjar)")
        parser.add_argument("--kind", choices=PROJECT_KINDS, default="executable", help="Project kind (default: executable)")

    def build_option(parser):
        parser.add_argument("--approve-build", action="store_true", help="Explicitly allow dependency build code to execute")

    p = command("init", cmd_init, "Initialize a manifest in the current directory")
    p.add_argument("name", nargs="?")
    project_options(p)
    p.add_argument("--scaffold", action="store_true", help="Also create a starter source file; never overwrite existing files")
    p = command("create", cmd_create, "Create a new project directory with a starter source file")
    p.add_argument("name")
    project_options(p)
    p = command("add", cmd_add, "Add and install a dependency (NAME[@CONSTRAINT] or registry:NAME)")
    p.add_argument("package")
    p.add_argument("--as", dest="alias")
    p.add_argument("--module")
    build_option(p)
    for name, handler, help_text in [
        ("install", cmd_install, "Resolve and install project dependencies"),
        ("sync", cmd_sync, "Synchronize dependencies only when required"),
    ]:
        p = command(name, handler, help_text)
        p.add_argument("--offline", action="store_true", help="Check the existing lock and cache without network, writes or builds")
        build_option(p)
    p = command("update", cmd_update, "Select newer compatible dependencies")
    p.add_argument("package", nargs="?")
    build_option(p)
    p = command("remove", cmd_remove, "Remove a declared dependency", aliases=["uninstall"])
    p.add_argument("package")
    command("list", cmd_list, "List installed package versions")
    p = command("status", cmd_status, "Inspect declarations, lock and cache without network")
    p.add_argument("--json", action="store_true", help="Emit machine-readable JSON")
    p.add_argument("--check", action="store_true", help="Exit nonzero if dependencies require synchronization")
    p = command("search", cmd_search, "Search registry packages and versions")
    p.add_argument("query")
    p = command("info", cmd_info, "Show details for a registry package release")
    p.add_argument("package")
    p = command("build", cmd_build, "Build the current project with explicit approval")
    build_option(p)
    p = command("run", cmd_run, "Run the declared project entry")
    p.add_argument("args", nargs=argparse.REMAINDER)
    command("doctor", cmd_doctor, "Check available language toolchains")
    command("pack", cmd_pack, "Create a source archive and print its checksum")
    p = command("export-workspace", cmd_export_workspace, "Export installed Payjar sources as an offline IDE/SDK workspace")
    p.add_argument("entry")
    p.add_argument("-o", "--output", required=True)
    return ap


def main(argv=None):
    ap = make_parser()
    args = ap.parse_args(argv)
    if not hasattr(args, "fn"):
        ap.print_help()
        return 0
    try:
        args.fn(args)
    except (PjpmError, OSError, ValueError) as error:
        print(f"pjpm: error: {error}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
