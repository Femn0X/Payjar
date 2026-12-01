import argparse
import contextlib
import hashlib
import io
import json
import os
import tempfile
import unittest
import zipfile
from pathlib import Path
from unittest.mock import patch

import pjpm


def release(name, version, dependencies=None, commit=None, path=None):
    return {"name": name, "version": version, "dependencies": dependencies or {},
            "language": "python", "manifest": "pjpackage.toml",
            "commit": commit, "path": path or name}


class AtomicWriteTests(unittest.TestCase):
    def test_failed_replace_preserves_metadata_and_removes_temp(self):
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "manifest.toml"
            path.write_text("original", encoding="utf-8")
            with patch.object(pjpm.os, "replace", side_effect=OSError("disk failure")):
                with self.assertRaisesRegex(OSError, "disk failure"):
                    pjpm.atomic_write(path, "replacement")
            self.assertEqual(path.read_text(encoding="utf-8"), "original")
            self.assertEqual(list(path.parent.iterdir()), [path])

    def test_successful_replace_needs_no_post_commit_cleanup(self):
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "manifest.toml"
            path.write_text("original", encoding="utf-8")
            # An atomic replacement consumes the temporary file. No cleanup
            # operation should be able to turn that successful commit into an error.
            with patch.object(Path, "unlink", side_effect=OSError("cleanup failure")):
                pjpm.atomic_write(path, "replacement")
            self.assertEqual(path.read_text(encoding="utf-8"), "replacement")
            self.assertEqual(list(path.parent.iterdir()), [path])

    def test_failed_fsync_preserves_metadata_and_removes_stage(self):
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "manifest.toml"
            path.write_text("original", encoding="utf-8")
            with patch.object(pjpm.os, "fsync", side_effect=OSError("sync failure")):
                with self.assertRaisesRegex(OSError, "sync failure"):
                    pjpm.atomic_write(path, "replacement")
            self.assertEqual(path.read_text(encoding="utf-8"), "original")
            self.assertEqual(list(path.parent.iterdir()), [path])

    @unittest.skipIf(os.name == "nt", "POSIX permissions required")
    def test_preserves_mode_and_keeps_new_files_private(self):
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "manifest.toml"
            pjpm.atomic_write(path, "first")
            self.assertEqual(path.stat().st_mode & 0o077, 0)
            path.chmod(0o640)
            pjpm.atomic_write(path, "second")
            self.assertEqual(path.stat().st_mode & 0o777, 0o640)

    @unittest.skipIf(os.name == "nt", "symlink creation may require privileges")
    def test_rejects_metadata_symlink(self):
        with tempfile.TemporaryDirectory() as directory:
            target = Path(directory) / "target.toml"
            target.write_text("original", encoding="utf-8")
            path = Path(directory) / "manifest.toml"
            path.symlink_to(target)
            with self.assertRaisesRegex(pjpm.PjpmError, "linked metadata"):
                pjpm.atomic_write(path, "replacement")
            self.assertTrue(path.is_symlink())
            self.assertEqual(target.read_text(encoding="utf-8"), "original")

    def test_rejects_directory_as_metadata(self):
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "manifest.toml"
            path.mkdir()
            with self.assertRaisesRegex(pjpm.PjpmError, "non-file metadata"):
                pjpm.atomic_write(path, "replacement")
            self.assertTrue(path.is_dir())

    def test_atomic_write_creates_and_replaces_metadata(self):
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "manifest.toml"
            pjpm.atomic_write(path, "first")
            pjpm.atomic_write(path, "second")
            self.assertEqual(path.read_text(encoding="utf-8"), "second")
            self.assertEqual(list(path.parent.iterdir()), [path])


class ManifestTests(unittest.TestCase):
    def tearDown(self):
        pjpm.registry_index.cache_clear()

    def test_v2_manifest(self):
        with tempfile.TemporaryDirectory() as d:
            p = Path(d) / "pjpackage.toml"
            p.write_text('[package]\nschema=2\nname="demo"\nversion="1.2.3"\nlanguage="python"\n[dependencies]\n')
            m = pjpm.load_manifest(Path(d))
            self.assertEqual(m["name"], "demo")
            self.assertEqual(m["format"], "v2")

    def test_legacy_manifest(self):
        with tempfile.TemporaryDirectory() as d:
            root = Path(d)
            (root / "package.toml").write_text('description=""\nlanguage="payjar"\nbuild="PJC"\nversion="1.0"\n')
            self.assertEqual(pjpm.load_manifest(root)["format"], "legacy")

    def test_init_pj_fallback(self):
        with tempfile.TemporaryDirectory() as d:
            (Path(d) / "init.pj").write_text('print("ok")')
            self.assertEqual(pjpm.load_manifest(Path(d))["format"], "legacy-init")

    def test_reject_unsafe_version_paths(self):
        for version in ("../outside", "1.0/../../outside", "1.0\\\\unsafe", ".", ".."):
            with self.subTest(version=version), self.assertRaises(pjpm.PjpmError):
                pjpm.safe_version(version)

    def test_v2_manifest_accepts_build_metadata(self):
        with tempfile.TemporaryDirectory() as directory:
            (Path(directory) / "pjpackage.toml").write_text(chr(10).join([
                "[package]", "schema=2", 'name="demo"',
                'version="1.2.3+build.4"', 'language="python"', ""
            ]))
            self.assertEqual(pjpm.load_manifest(Path(directory))["version"], "1.2.3+build.4")

    def test_search_exact_legacy_version(self):
        fake_catalog = [
            release("Geometry", "2.0.0"),
            release("Geometry", "1.0"),
        ]
        with patch.object(pjpm, "registry_dirs", return_value=["Geometry"]), \
             patch.object(pjpm, "registry_candidates", return_value=fake_catalog):
            out = io.StringIO()
            with contextlib.redirect_stdout(out):
                pjpm.cmd_search(argparse.Namespace(query="Geometry@1.0"))
        self.assertEqual(out.getvalue().strip(), "Geometry 1.0 [python]")

    def test_search_ranges_include_matching_historical_versions(self):
        fake_catalog = [
            release("example", "2.0.0"),
            release("example", "1.3.0"),
            release("example", "1.0.0"),
        ]
        with patch.object(pjpm, "registry_dirs", return_value=["example"]), \
             patch.object(pjpm, "registry_candidates", return_value=fake_catalog):
            out = io.StringIO()
            with contextlib.redirect_stdout(out):
                pjpm.cmd_search(argparse.Namespace(query="exa@^1.0.0"))
        self.assertIn("example 1.3.0", out.getvalue())
        self.assertIn("example 1.0.0", out.getvalue())
        self.assertNotIn("example 2.0.0", out.getvalue())

    def test_info_exact_version(self):
        fake_catalog = [release("Geometry", "2.0.0"), release("Geometry", "1.0")]
        with patch.object(pjpm, "registry_candidates", return_value=fake_catalog):
            out = io.StringIO()
            with contextlib.redirect_stdout(out):
                pjpm.cmd_info(argparse.Namespace(package="Geometry@1.0"))
        data = json.loads(out.getvalue())
        self.assertEqual(data["version"], "1.0")
        self.assertEqual(data["available_versions"], ["2.0.0", "1.0"])

    def test_add_outside_project_has_actionable_error(self):
        with tempfile.TemporaryDirectory() as directory:
            old_dir = os.getcwd()
            try:
                os.chdir(directory)
                with self.assertRaisesRegex(pjpm.PjpmError, "pjpm init"):
                    pjpm.cmd_add(argparse.Namespace(package="Geometry@1.0"))
            finally:
                os.chdir(old_dir)

    def write_config(self, version='"1.0"'):
        Path("config.toml").write_text(chr(10).join([
            "[dependencies]", "Geometry = " + version, ""
        ]))

    def test_config_only_dependencies(self):
        with tempfile.TemporaryDirectory() as directory:
            cwd = os.getcwd()
            try:
                os.chdir(directory)
                self.write_config()
                self.assertEqual(pjpm.project_dependencies(), {"Geometry": "1.0"})
            finally:
                os.chdir(cwd)

    def test_config_rejects_non_string_constraints(self):
        with tempfile.TemporaryDirectory() as directory:
            cwd = os.getcwd()
            try:
                os.chdir(directory)
                self.write_config("1.0")
                with self.assertRaisesRegex(pjpm.PjpmError, "constraint string"):
                    pjpm.project_dependencies()
            finally:
                os.chdir(cwd)

    def test_sync_skips_existing_local_package(self):
        with tempfile.TemporaryDirectory() as directory:
            cwd = os.getcwd()
            try:
                os.chdir(directory)
                self.write_config()
                Path("Geometry").mkdir()
                Path("Geometry/init.pj").write_text("package Geometry;")
                with patch.object(pjpm, "resolve_graph") as resolve:
                    pjpm.cmd_sync(argparse.Namespace())
                resolve.assert_not_called()
                self.assertFalse(Path(".pjpm").exists())
            finally:
                os.chdir(cwd)

    def test_sync_installs_only_when_missing_and_caches_lock(self):
        with tempfile.TemporaryDirectory() as directory:
            cwd = os.getcwd()
            try:
                os.chdir(directory)
                self.write_config()
                meta = release("Geometry", "1.0", commit="a" * 40)
                record = {"name": "Geometry", "version": "1.0", "registry": pjpm.REGISTRY,
                          "commit": "a" * 40, "path": "Geometry", "sha256": "e" * 64}

                def fake_install(_meta, expected_sha256=None):
                    root = Path(".pjpm/packages/Geometry/1.0")
                    root.mkdir(parents=True, exist_ok=True)
                    (root / "init.pj").write_text("package Geometry;")
                    (root / ".pjpm-source.json").write_text(json.dumps(record))
                    return record

                with patch.object(pjpm, "resolve_graph", return_value=[meta]) as resolve, \
                     patch.object(pjpm, "install_package", side_effect=fake_install) as install:
                    pjpm.cmd_sync(argparse.Namespace())
                    pjpm.cmd_sync(argparse.Namespace())
                self.assertEqual(resolve.call_count, 1)
                self.assertEqual(install.call_count, 1)
                self.assertEqual(pjpm.read_lock()["project_dependencies"], {"Geometry": "1.0"})
                self.assertTrue(Path(".pjpm/packages/Geometry/1.0/init.pj").is_file())
            finally:
                os.chdir(cwd)

    def test_version_constraints(self):
        self.assertTrue(pjpm.version_ok("1.4.0", "^1.2.0"))
        self.assertFalse(pjpm.version_ok("2.0.0", "^1.2.0"))
        self.assertTrue(pjpm.version_ok("1.4.2", "~1.4.0"))
        self.assertTrue(pjpm.version_ok("1.4.2", ">=1.2.0,<2.0.0"))
        self.assertFalse(pjpm.version_ok("2.0.0", ">=1.2.0,<2.0.0"))
        self.assertTrue(pjpm.version_ok("1.0", "1.0"))  # old Geometry version
        self.assertTrue(pjpm.version_ok("1.0.0-beta", ">=1.0.0-alpha,<1.0.0"))
        self.assertFalse(pjpm.version_ok("1.0.0-beta", "=1.0.0"))
        self.assertTrue(pjpm.version_ok("1.0.0", ">1.0.0-beta"))
        self.assertTrue(pjpm.version_ok("0.2.9", "^0.2.0"))
        self.assertFalse(pjpm.version_ok("0.3.0", "^0.2.0"))

    def test_transitive_resolution_order(self):
        catalog = {
            "alpha": [release("alpha", "1.0.0", {"beta": "^1.0.0"})],
            "beta": [release("beta", "1.2.0")],
        }
        with patch.object(pjpm, "registry_candidates", side_effect=lambda n: catalog[n]):
            self.assertEqual([x["name"] for x in pjpm.resolve_graph({"alpha": "*"})], ["beta", "alpha"])

    def test_dependency_cycle(self):
        catalog = {
            "alpha": [release("alpha", "1.0.0", {"beta": "*"})],
            "beta": [release("beta", "1.0.0", {"alpha": "*"})],
        }
        with patch.object(pjpm, "registry_candidates", side_effect=lambda n: catalog[n]):
            with self.assertRaisesRegex(pjpm.PjpmError, "cycle"):
                pjpm.resolve_graph({"alpha": "*"})

    def test_highest_matching_version(self):
        catalog = {"alpha": [release("alpha", "2.0.0"), release("alpha", "1.4.0"), release("alpha", "1.0.0")]}
        with patch.object(pjpm, "registry_candidates", side_effect=lambda n: catalog[n]):
            result = pjpm.resolve_graph({"alpha": "^1.0.0"})
        self.assertEqual(result[0]["version"], "1.4.0")

    def test_backtracking_when_newest_conflicts(self):
        catalog = {
            "alpha": [release("alpha", "1.2.0", {"beta": "^2.0.0"}),
                      release("alpha", "1.0.0", {"beta": "^1.0.0"})],
            "beta": [release("beta", "2.1.0"), release("beta", "1.1.0")],
        }
        with patch.object(pjpm, "registry_candidates", side_effect=lambda n: catalog[n]):
            result = pjpm.resolve_graph({"alpha": "*", "beta": "^1.0.0"})
        self.assertEqual({m["name"]: m["version"] for m in result}, {"alpha": "1.0.0", "beta": "1.1.0"})

    def test_pinned_lock_preferred_to_new_release(self):
        pinned = release("alpha", "1.0.0", commit="a" * 40)
        catalog = [release("alpha", "2.0.0", commit="b" * 40), pinned]
        old = {"alpha": {"name": "alpha", "version": "1.0.0", "commit": "a" * 40,
                         "path": "alpha", "registry": pjpm.REGISTRY}}
        with patch.object(pjpm, "registry_candidates", return_value=catalog), \
             patch.object(pjpm, "read_registry_manifest", return_value=pinned):
            result = pjpm.resolve_graph({"alpha": "*"}, locked=old)
        self.assertEqual(result[0]["version"], "1.0.0")
        self.assertEqual(result[0]["commit"], "a" * 40)

    def test_index_selects_committed_versions(self):
        index = {"alpha": {
            "1.0.0": {"commit": "a" * 40, "path": "releases/alpha/1.0.0"},
            "2.0.0": {"commit": "b" * 40, "path": "releases/alpha/2.0.0"},
        }}
        def fake_manifest(name, ref, path):
            version = path.rsplit("/", 1)[-1]
            return release(name, version, commit=ref, path=path)
        with patch.object(pjpm, "registry_index", return_value=index), \
             patch.object(pjpm, "read_registry_manifest", side_effect=fake_manifest):
            releases = pjpm.registry_candidates("alpha")
        self.assertEqual([item["version"] for item in releases], ["2.0.0", "1.0.0"])
        self.assertEqual(releases[0]["commit"], "b" * 40)

    def test_index_rejects_mutable_ref(self):
        pjpm.registry_index.cache_clear()
        with patch.object(pjpm, "http", return_value=json.dumps({
            "schema": 1, "packages": {"alpha": {"1.0.0": {"commit": "main", "path": "alpha"}}}
        })):
            with self.assertRaisesRegex(pjpm.PjpmError, "commit SHA"):
                pjpm.registry_index()

    def test_index_missing_means_legacy_root(self):
        with patch.object(pjpm, "registry_index", return_value={}), \
             patch.object(pjpm, "read_registry_manifest", return_value=release("Geometry", "1.0")) as get:
            result = pjpm.registry_candidates("Geometry")
        self.assertEqual(result[0]["version"], "1.0")
        get.assert_called_once_with("Geometry", "main", "Geometry")

    def test_manifest_version_must_match_index(self):
        with patch.object(pjpm, "registry_index", return_value={
            "alpha": {"1.0.0": {"commit": "a" * 40, "path": "alpha"}}}), \
             patch.object(pjpm, "read_registry_manifest", return_value=release("alpha", "2.0.0")):
            with self.assertRaisesRegex(pjpm.PjpmError, "differs"):
                pjpm.registry_candidates("alpha")

    def test_source_path_cannot_escape(self):
        for path in ("../secret", "/etc", "a//b", "a\\b"):
            with self.subTest(path=path), self.assertRaises(pjpm.PjpmError):
                pjpm.safe_registry_path(path)

    def test_install_nested_immutable_source_and_digest(self):
        source = release("alpha", "1.0.0", commit="a" * 40, path="releases/alpha/1.0.0")
        buf = io.BytesIO()
        with zipfile.ZipFile(buf, "w") as archive:
            archive.writestr("registry-snapshot/releases/alpha/1.0.0/pjpackage.toml",
                             '[package]\nschema=2\nname="alpha"\nversion="1.0.0"\nlanguage="python"\n')
            archive.writestr("registry-snapshot/releases/alpha/1.0.0/src/main.py", "print('hello')")
        binary = buf.getvalue()
        with tempfile.TemporaryDirectory() as temp, patch.object(pjpm, "http", return_value=binary):
            old_cwd = os.getcwd()
            try:
                os.chdir(temp)
                with self.assertRaisesRegex(pjpm.PjpmError, "integrity mismatch"):
                    pjpm.install_package(source, expected_sha256="0" * 64)
                record = pjpm.install_package(source, expected_sha256=hashlib.sha256(binary).hexdigest())
                installed = Path(".pjpm/packages/alpha/1.0.0/src/main.py")
                self.assertTrue(installed.is_file())
                self.assertEqual(record["commit"], "a" * 40)
                self.assertEqual(record["path"], "releases/alpha/1.0.0")
            finally:
                os.chdir(old_cwd)


    @unittest.skipIf(os.name == "nt", "symlink creation may require privileges")
    def test_install_rejects_linked_cache_ancestor(self):
        with tempfile.TemporaryDirectory() as temp:
            cwd = os.getcwd()
            try:
                os.chdir(temp)
                Path("other").mkdir()
                Path(".pjpm").symlink_to("other", target_is_directory=True)
                with patch.object(pjpm, "http") as request:
                    with self.assertRaisesRegex(pjpm.PjpmError, "unsafe installation directory"):
                        pjpm.install_package(release("alpha", "1.0.0"))
                    request.assert_not_called()
                self.assertEqual(list(Path("other").iterdir()), [])
            finally:
                os.chdir(cwd)

    def test_install_rejects_unsafe_archive_members(self):
        source = release("alpha", "1.0.0", commit="a" * 40)
        for member in ("registry/alpha/../outside", "registry/alpha/invalid:name", "registry/alpha/NUL.txt"):
            with self.subTest(member=member), tempfile.TemporaryDirectory() as temp:
                data = io.BytesIO()
                with zipfile.ZipFile(data, "w") as archive:
                    archive.writestr("registry/alpha/init.pj", "package alpha;")
                    archive.writestr(member, "invalid")
                cwd = os.getcwd()
                try:
                    os.chdir(temp)
                    with patch.object(pjpm, "http", return_value=data.getvalue()):
                        with self.assertRaisesRegex(pjpm.PjpmError, "unsafe path"):
                            pjpm.install_package(source)
                    self.assertFalse(Path(".pjpm/packages/alpha/1.0.0").exists())
                finally:
                    os.chdir(cwd)

    def test_invalid_replacement_archive_preserves_old_package(self):
        source = release("alpha", "1.0.0", commit="a" * 40)

        def archive_with(member, text=""):
            stream = io.BytesIO()
            with zipfile.ZipFile(stream, "w") as archive:
                archive.writestr(member, text)
            return stream.getvalue()

        with tempfile.TemporaryDirectory() as temp:
            cwd = os.getcwd()
            try:
                os.chdir(temp)
                with patch.object(pjpm, "http", return_value=archive_with(
                    "registry/alpha/main.py", "original"
                )):
                    pjpm.install_package(source)
                dest = Path(".pjpm/packages/alpha/1.0.0")
                old_marker = (dest / ".pjpm-source.json").read_bytes()
                for member, message in [
                    ("registry/alpha/empty/", "no source files"),
                    ("registry/alpha/.pjpm-source.json", "reserved installation marker"),
                ]:
                    with self.subTest(member=member), patch.object(
                        pjpm, "http", return_value=archive_with(member)
                    ):
                        with self.assertRaisesRegex(pjpm.PjpmError, message):
                            pjpm.install_package(source)
                        self.assertEqual((dest / "main.py").read_text(), "original")
                        self.assertEqual((dest / ".pjpm-source.json").read_bytes(), old_marker)
                        self.assertEqual(list(dest.parent.glob(".pjpm-*")), [])
            finally:
                os.chdir(cwd)

    def test_failed_cache_replacement_preserves_old_package(self):
        source = release("alpha", "1.0.0", commit="a" * 40)

        def archive_with(text):
            stream = io.BytesIO()
            with zipfile.ZipFile(stream, "w") as archive:
                archive.writestr("registry-snapshot/alpha/main.py", text)
            return stream.getvalue()

        with tempfile.TemporaryDirectory() as temp:
            cwd = os.getcwd()
            try:
                os.chdir(temp)
                with patch.object(pjpm, "http", return_value=archive_with("first")):
                    pjpm.install_package(source)
                dest = Path(".pjpm/packages/alpha/1.0.0")
                original_marker = (dest / ".pjpm-source.json").read_bytes()
                rename = Path.rename

                def fail_stage_rename(path, target):
                    if path.name.startswith(".pjpm-stage-"):
                        raise OSError("simulated replacement failure")
                    return rename(path, target)

                with patch.object(pjpm, "http", return_value=archive_with("second")), \
                     patch.object(Path, "rename", fail_stage_rename):
                    with self.assertRaisesRegex(OSError, "simulated replacement failure"):
                        pjpm.install_package(source)

                self.assertEqual((dest / "main.py").read_text(), "first")
                self.assertEqual((dest / ".pjpm-source.json").read_bytes(), original_marker)
                self.assertEqual(list(dest.parent.glob(".pjpm-*")), [])
            finally:
                os.chdir(cwd)

    def test_cached_release_replaced_if_archive_changes(self):
        source = release("alpha", "1.0.0", commit="a" * 40)
        def archive_with(text):
            stream = io.BytesIO()
            with zipfile.ZipFile(stream, "w") as archive:
                archive.writestr("registry-snapshot/alpha/main.py", text)
            return stream.getvalue()
        first = archive_with("first")
        second = archive_with("second")
        with tempfile.TemporaryDirectory() as temp:
            cwd = os.getcwd()
            try:
                os.chdir(temp)
                with patch.object(pjpm, "http", return_value=first):
                    pjpm.install_package(source)
                with patch.object(pjpm, "http", return_value=second):
                    result = pjpm.install_package(source)
                self.assertEqual(Path(".pjpm/packages/alpha/1.0.0/main.py").read_text(), "second")
                marker = json.loads(Path(".pjpm/packages/alpha/1.0.0/.pjpm-source.json").read_text())
                self.assertEqual(marker["sha256"], result["sha256"])
            finally:
                os.chdir(cwd)



class PortableWorkspaceTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.cwd = Path.cwd()
        os.chdir(self.temp.name)
        self.addCleanup(self.temp.cleanup)
        self.addCleanup(os.chdir, self.cwd)
        Path("src").mkdir()
        Path("src/main.pj").write_text('import Demo; public class main(@self) { println(answer()); }', encoding="utf-8")

    def install(self, language="payjar"):
        record = {"name":"Demo", "version":"1.0.0", "commit":"a"*40, "path":"Demo", "sha256":"b"*64, "registry":pjpm.REGISTRY}
        folder = Path(".pjpm/packages/Demo/1.0.0")
        folder.mkdir(parents=True)
        (folder / ".pjpm-source.json").write_text(json.dumps(record), encoding="utf-8")
        (folder / "pjpackage.toml").write_text(f'[package]\nschema=2\nname="Demo"\nversion="1.0.0"\nlanguage="{language}"\n', encoding="utf-8")
        (folder / "init.pj").write_text("package Demo; func answer() -> Int { return 42; }", encoding="utf-8")
        Path("pjpm.lock").write_text(json.dumps({"lock_version":1, "packages":[record], "project_dependencies":{"Demo":"1.0.0"}}), encoding="utf-8")
        Path("config.toml").write_text('[dependencies]\nDemo="1.0.0"\n', encoding="utf-8")
        return folder

    def test_missing_payjar_entry_invalidates_cache(self):
        folder = self.install()
        self.assertTrue(pjpm.packages_ready({"Demo": "1.0.0"}))
        (folder / "init.pj").unlink()
        self.assertFalse(pjpm.packages_ready({"Demo": "1.0.0"}))
        with self.assertRaisesRegex(pjpm.PjpmError, "offline cache"):
            pjpm.verify_offline({"Demo": "1.0.0"}, argparse.Namespace())

    def test_locked_export_is_offline_and_deterministic(self):
        self.install()
        Path("secret.txt").write_text("not source")
        Path(".hidden").mkdir()
        Path(".hidden/private.pj").write_text("not included")
        with patch.object(pjpm, "http", side_effect=AssertionError("network")), patch.object(pjpm, "run_vector", side_effect=AssertionError("adapter")):
            bundle = pjpm.export_workspace("src/main.pj")
            self.assertEqual(list(bundle["files"]), ["Demo/init.pj", "src/main.pj"])
            self.assertEqual(bundle["entry"], "src/main.pj")
            self.assertEqual(bundle, pjpm.export_workspace("src/main.pj"))
            pjpm.cmd_export_workspace(argparse.Namespace(entry="src/main.pj", output="workspace.json"))
            self.assertEqual(json.loads(Path("workspace.json").read_text()), bundle)
            with self.assertRaises(FileExistsError):
                pjpm.cmd_export_workspace(argparse.Namespace(entry="src/main.pj", output="workspace.json"))

    def test_local_source_has_priority(self):
        self.install()
        Path("Demo").mkdir()
        Path("Demo/init.pj").write_text("package Demo; func answer() -> Int { return 7; }")
        # A stale remote lock is ignored for a local source.
        self.assertIn("return 7", pjpm.export_workspace("src/main.pj")["files"]["Demo/init.pj"])

    def test_foreign_language_and_stale_lock_rejected(self):
        folder = self.install(language="python")
        with self.assertRaisesRegex(pjpm.PjpmError, "runtime adapter"):
            pjpm.export_workspace("src/main.pj")
        (folder / ".pjpm-source.json").write_text("{}")
        with self.assertRaisesRegex(pjpm.PjpmError, "run pjpm sync"):
            pjpm.export_workspace("src/main.pj")

    def test_invalid_entries_and_missing_lock(self):
        for entry in ("../src/main.pj", "/src/main.pj", "C:/main.pj", "src//main.pj"):
            with self.subTest(entry=entry), self.assertRaises(pjpm.PjpmError):
                pjpm.export_workspace(entry)
        Path("config.toml").write_text('[dependencies]\nDemo="1.0.0"\n')
        with self.assertRaisesRegex(pjpm.PjpmError, "run pjpm sync"):
            pjpm.export_workspace("src/main.pj")

    @unittest.skipIf(os.name == "nt", "symlink creation may require privileges")
    def test_source_symlink_rejected(self):
        Path("src/linked.pj").symlink_to("main.pj")
        with self.assertRaisesRegex(pjpm.PjpmError, "not a regular"):
            pjpm.export_workspace("src/main.pj")



class ProjectWorkflowTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.cwd = Path.cwd()
        os.chdir(self.temp.name)
        self.addCleanup(self.temp.cleanup)
        self.addCleanup(os.chdir, self.cwd)

    def test_create_payjar_project(self):
        self.assertEqual(pjpm.main(["create", "demo"]), 0)
        manifest = pjpm.load_manifest(Path("demo"))
        self.assertEqual(manifest["language"], "payjar")
        self.assertEqual(manifest["kind"], "executable")
        self.assertEqual(manifest["runtime"]["entry"], "main.pj")
        self.assertIn("public class main(@self)", Path("demo/main.pj").read_text())
        self.assertEqual(pjpm.main(["create", "demo"]), 1)

    def test_language_templates_and_library(self):
        self.assertEqual(pjpm.main(["create", "Demo", "--kind", "library"]), 0)
        self.assertIn("package Demo;", Path("Demo/init.pj").read_text())
        self.assertEqual(pjpm.main(["create", "py-demo", "--language", "python"]), 0)
        self.assertTrue(Path("py-demo/src/main.py").is_file())
        self.assertEqual(pjpm.main(["create", "js-demo", "--language", "javascript"]), 0)
        self.assertTrue(Path("js-demo/src/main.mjs").is_file())
        self.assertEqual(pjpm.main(["create", "bad-name", "--kind", "library"]), 1)
        self.assertFalse(Path("bad-name").exists())

    def test_init_preserves_source_and_legacy_manifest(self):
        Path("main.pj").write_text("existing source")
        self.assertEqual(pjpm.main(["init", "demo", "--scaffold"]), 1)
        self.assertFalse(Path("config.toml").exists())
        self.assertEqual(pjpm.main(["init", "demo"]), 0)
        self.assertEqual(Path("main.pj").read_text(), "existing source")
        self.assertEqual(pjpm.main(["init", "demo"]), 1)
        Path("config.toml").unlink()
        Path("package.toml").write_text('language="payjar"')
        self.assertEqual(pjpm.main(["init", "demo"]), 1)

    def test_status_and_offline_are_nonmutating(self):
        Path("config.toml").write_text('[dependencies]\nDemo="1.0.0"\n')
        with patch.object(pjpm, "http", side_effect=AssertionError("network")), patch.object(pjpm, "run_vector", side_effect=AssertionError("build")):
            out = io.StringIO()
            with contextlib.redirect_stdout(out):
                self.assertEqual(pjpm.main(["status", "--json"]), 0)
            self.assertFalse(json.loads(out.getvalue())["ready"])
            self.assertEqual(pjpm.main(["status", "--check"]), 1)
            self.assertEqual(pjpm.main(["install", "--offline"]), 1)
            self.assertFalse(Path(".pjpm").exists())
            self.assertFalse(Path("pjpm.lock").exists())
            Path("Demo").mkdir()
            Path("Demo/init.pj").write_text("package Demo;")
            self.assertEqual(pjpm.main(["sync", "--offline"]), 0)
            self.assertEqual(pjpm.main(["sync", "--offline", "--approve-build"]), 1)

    def test_help_without_command_and_alias(self):
        out = io.StringIO()
        with contextlib.redirect_stdout(out):
            self.assertEqual(pjpm.main([]), 0)
        self.assertIn("status", out.getvalue())
        self.assertEqual(pjpm.make_parser().parse_args(["uninstall", "demo"]).fn, pjpm.cmd_remove)



class ForeignCacheTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.cwd = Path.cwd()
        os.chdir(self.temp.name)
        self.addCleanup(self.temp.cleanup)
        self.addCleanup(os.chdir, self.cwd)
        Path("config.toml").write_text('[package]\nname="app"\nversion="1.0.0"\nlanguage="payjar"\n[dependencies]\n')
        self.record = {"example": {"name": "example", "language": "python",
                                   "version": "1.0.0", "module": "example"}}

    def test_implicit_sync_does_not_run_foreign_installers(self):
        pjpm.write_foreign(pjpm.FOREIGN_MANIFEST, self.record)
        with patch.object(pjpm, "install_foreign") as install:
            with self.assertRaisesRegex(pjpm.PjpmError, "pjpm install explicitly"):
                pjpm.cmd_sync(argparse.Namespace())
            install.assert_not_called()
        self.assertFalse(Path(".pjpm").exists())
        self.assertFalse(pjpm.offline_status()["ready"])

    def test_explicit_foreign_add_works_with_config_manifest(self):
        with patch.object(pjpm, "install_foreign", return_value=self.record) as install:
            args = pjpm.make_parser().parse_args(["add", "python:example@1.0.0", "--module", "example"])
            args.fn(args)
            install.assert_called_once_with(self.record)
        self.assertEqual(pjpm.read_foreign(), self.record)

    def test_ambiguous_registry_discovery_is_explicit(self):
        matches = [json.dumps({"info": {"name": "example", "version": "1.0.0"}}),
                   json.dumps({"name": "example", "version": "1.0.0"})]
        with patch.object(pjpm, "http", side_effect=matches):
            with self.assertRaisesRegex(pjpm.PjpmError, "multiple registries"):
                pjpm.discover_foreign("example")


class DependencyLifecycleTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.cwd = Path.cwd()
        os.chdir(self.temp.name)
        self.addCleanup(self.temp.cleanup)
        self.addCleanup(os.chdir, self.cwd)
        Path("pjpackage.toml").write_text('[package]\nschema=2\nname="demo"\nversion="1.0.0"\nlanguage="payjar"\n[dependencies]\nalpha="1.0.0"\n[runtime]\nalpha="preserve this"\n')
        self.alpha = release("alpha", "1.0.0", commit="a"*40)
        self.beta = release("beta", "1.0.0", {"alpha":"1.0.0"}, commit="b"*40)
        self.record = {"name":"alpha","version":"1.0.0","commit":"a"*40,
                       "path":"alpha","sha256":"c"*64,"registry":pjpm.REGISTRY}
        pjpm.lock_write([self.record], replace_all=True, requirements={"alpha":"1.0.0"})

    def test_scoped_edit_preserves_unrelated_key(self):
        text = Path("pjpackage.toml").read_text()
        changed = pjpm.edit_dependency(text, "alpha", None)
        import tomllib
        self.assertEqual(tomllib.loads(changed)["runtime"]["alpha"], "preserve this")
        self.assertEqual(tomllib.loads(changed)["dependencies"], {})
        changed = pjpm.edit_dependency(changed, "new.name", "^1.0.0")
        self.assertEqual(tomllib.loads(changed)["dependencies"], {"new.name":"^1.0.0"})

    def test_add_and_remove_preserve_transitive_pin_and_cache(self):
        def fake_install(meta, expected_sha256=None):
            if meta["name"] == "alpha":
                self.assertEqual(expected_sha256, "c"*64)
                return self.record
            # The installer now inspects manifests to decide whether to prepare
            # foreign runtimes; represent a successfully extracted native package.
            beta = Path(".pjpm/packages/beta/1.0.0")
            beta.mkdir(parents=True, exist_ok=True)
            (beta / "init.pj").write_text("package beta;")
            return {"name":"beta","version":"1.0.0","commit":"b"*40,
                    "path":"beta","sha256":"d"*64,"registry":pjpm.REGISTRY}
        cache = Path(".pjpm/packages/alpha/1.0.0")
        cache.mkdir(parents=True)
        (cache / "init.pj").write_text("package alpha;")
        with patch.object(pjpm, "registry_candidates", side_effect=lambda n: [self.alpha if n=="alpha" else self.beta]), \
             patch.object(pjpm, "read_registry_manifest", side_effect=lambda n, ref, path: self.alpha if n=="alpha" else self.beta), \
             patch.object(pjpm, "install_package", side_effect=fake_install):
            pjpm.cmd_add(argparse.Namespace(package="beta@1.0.0"))
            pjpm.cmd_remove(argparse.Namespace(package="alpha"))
        self.assertEqual(pjpm.load_manifest()["dependencies"], {"beta":"1.0.0"})
        self.assertEqual(set(pjpm.locked_records()), {"alpha","beta"})
        self.assertTrue((cache / "init.pj").is_file())
        self.assertEqual(pjpm.read_lock()["project_dependencies"], {"beta":"1.0.0"})

    def test_failed_install_keeps_metadata(self):
        old_manifest = Path("pjpackage.toml").read_bytes()
        old_lock = Path("pjpm.lock").read_bytes()
        with patch.object(pjpm, "install_graph", side_effect=pjpm.PjpmError("download failed")):
            with self.assertRaisesRegex(pjpm.PjpmError, "download failed"):
                pjpm.cmd_add(argparse.Namespace(package="beta"))
        self.assertEqual(Path("pjpackage.toml").read_bytes(), old_manifest)
        self.assertEqual(Path("pjpm.lock").read_bytes(), old_lock)

    def test_failed_lock_write_restores_manifest(self):
        path = Path("pjpackage.toml")
        # Explicit CRLF fixture runs the Windows regression on every OS.
        path.write_bytes(path.read_text(encoding="utf-8").replace("\n", "\r\n").encode("utf-8"))
        old_manifest = path.read_bytes()
        with patch.object(pjpm, "install_graph", return_value=[]), patch.object(pjpm, "lock_write", side_effect=OSError("disk full")):
            with self.assertRaises(OSError):
                pjpm.cmd_remove(argparse.Namespace(package="alpha"))
        self.assertEqual(Path("pjpackage.toml").read_bytes(), old_manifest)



class ConfigPathDependencyTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.cwd = Path.cwd()
        os.chdir(self.temp.name)
        self.addCleanup(self.temp.cleanup)
        self.addCleanup(os.chdir, self.cwd)
        Path("app").mkdir()
        Path("Lib/src").mkdir(parents=True)
        Path("Lib/config.toml").write_text('[package]\nname="Lib"\nversion="1.0.0"\n[lib]\nname="Lib"\npath="src/lib.pj"\n[dependencies]\nHelper="2.0.0"\n')
        Path("Lib/src/lib.pj").write_text("package Lib; func hello() -> Int { return 42; }")
        os.chdir("app")
        Path("config.toml").write_text('[package]\nname="app"\nversion="1.0.0"\n[dependencies]\nLib={path="../Lib",version="^1.0.0"}\n')

    def test_expands_local_dependencies_without_network(self):
        with patch.object(pjpm, "http", side_effect=AssertionError("network")):
            roots, local = pjpm.dependency_graph_inputs(pjpm.project_dependencies())
        self.assertEqual(roots, {"Helper":"2.0.0"})
        self.assertEqual(local["Lib"], Path("../Lib").resolve())

    def test_local_version_mismatch_and_missing_entry(self):
        with self.assertRaisesRegex(pjpm.PjpmError, "local version"):
            pjpm.remote_dependencies({"Lib":{"path":"../Lib","version":"2.0.0"}})
        Path("../Lib/src/lib.pj").unlink()
        with self.assertRaisesRegex(pjpm.PjpmError, "library entry"):
            pjpm.remote_dependencies(pjpm.project_dependencies())

    def test_portable_export_includes_explicit_local_library(self):
        config = Path("../Lib/config.toml")
        config.write_text(config.read_text().split("[dependencies]")[0])
        Path("main.pj").write_text("import Lib; public class main(@self) { println(hello()); }")
        with patch.object(pjpm, "http", side_effect=AssertionError("network")):
            bundle = pjpm.export_workspace("main.pj")
        self.assertIn("Lib/init.pj", bundle["files"])
        self.assertIn("package Lib;", bundle["files"]["Lib/init.pj"])

    def test_malformed_config_reports_package_errors(self):
        for suffix in ('bin = 3', 'bin = [1]', 'bin = [{}]', 'lib = "x"', 'dependencies = 7'):
            with self.subTest(suffix=suffix):
                Path("config.toml").write_text(suffix + '\n[package]\nname="app"\nversion="1.0.0"\n')
                with self.assertRaises(pjpm.PjpmError):
                    pjpm.load_manifest()

    def test_config_registry_release(self):
        text = '[package]\nname="Lib"\nversion="1.0.0"\n[lib]\nname="Lib"\npath="src/lib.pj"\n'
        with patch.object(pjpm, "http", return_value=text):
            meta = pjpm.read_registry_manifest("Lib", "a"*40, "Lib")
        self.assertEqual(meta["manifest"], "config.toml")
        self.assertEqual(meta["language"], "payjar")


if __name__ == "__main__":
    unittest.main()
