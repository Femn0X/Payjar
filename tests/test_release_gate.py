import tempfile
import unittest
from pathlib import Path

from scripts.release_gate import REQUIRED_WORKFLOWS, GateError, select_main_run, verify_version


class ReleaseGateTests(unittest.TestCase):
    sha = "a" * 40

    def run_record(self, **changes):
        return {"id": 1, "head_sha": self.sha, "head_branch": "main",
                "event": "push", "status": "completed", "conclusion": "success", **changes}

    def test_foreign_bridge_is_required_for_release(self):
        self.assertIn("foreign-bridge.yml", REQUIRED_WORKFLOWS)

    def test_exact_main_commit_required(self):
        self.assertEqual(select_main_run([self.run_record()], self.sha, "sdk.yml"), 1)
        for changes in ({"head_sha": "b"*40}, {"head_branch": "feature"},
                        {"event": "pull_request"}, {"status": "in_progress"},
                        {"conclusion": "failure"}, {"conclusion": "skipped"}):
            with self.subTest(changes=changes), self.assertRaises(GateError):
                select_main_run([self.run_record(**changes)], self.sha, "sdk.yml")

    def test_latest_run_must_pass(self):
        with self.assertRaises(GateError):
            select_main_run([self.run_record(), self.run_record(id=2, conclusion="failure")], self.sha, "sdk.yml")

    def test_security_workflow_is_required(self):
        self.assertIn("security.yml", REQUIRED_WORKFLOWS)
        self.assertEqual(select_main_run([self.run_record()], self.sha, "security.yml"), 1)
        for runs in ([], [self.run_record(head_sha="b"*40)],
                     [self.run_record(head_branch="feature")],
                     [self.run_record(event="pull_request")],
                     [self.run_record(conclusion="failure")],
                     [self.run_record(), self.run_record(id=2, status="in_progress")],
                     [self.run_record(), self.run_record(id=2, conclusion="cancelled")]):
            with self.subTest(runs=runs), self.assertRaises(GateError):
                select_main_run(runs, self.sha, "security.yml")

    def test_tag_matches_version(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            (root / "Cargo.toml").write_text('[package]\nversion="1.5.0"\n')
            verify_version("v1.5.0", root)
            for tag in ("v1.4.0", "1.5.0", "v1.5.0-extra"):
                with self.assertRaises(GateError):
                    verify_version(tag, root)

    def test_prerelease_tag_matches_version(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            (root / "Cargo.toml").write_text('[package]\nversion="1.5.1-1"\n')
            verify_version("v1.5.1-1", root)
            for tag in ("v1.5.1", "v1.5.1-2"):
                with self.assertRaises(GateError):
                    verify_version(tag, root)
