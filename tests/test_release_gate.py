import tempfile
import unittest
from pathlib import Path

from scripts.release_gate import REQUIRED_WORKFLOWS, GateError, select_main_run, verify_security, verify_version


class ReleaseGateTests(unittest.TestCase):
    sha = "a" * 40

    def run_record(self, **changes):
        return {"id": 1, "head_sha": self.sha, "head_branch": "main",
                "event": "push", "status": "completed", "conclusion": "success", **changes}

    def scan(self, **changes):
        return {"id": 1, "name": "Perch Scan", "app": {"slug": "perchcode-bot"},
                "status": "completed", "conclusion": "success", **changes}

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

    def test_security_app_and_latest_conclusion(self):
        verify_security([self.scan()])
        for checks in ([], [self.scan(app={"slug": "other-app"})],
                       [self.scan(conclusion="failure")], [self.scan(), self.scan(id=2, status="in_progress")]):
            with self.subTest(checks=checks), self.assertRaises(GateError):
                verify_security(checks)

    def test_tag_matches_version(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            (root / "Cargo.toml").write_text('[package]\nversion="1.5.0"\n')
            verify_version("v1.5.0", root)
            for tag in ("v1.4.0", "1.5.0", "v1.5.0-extra"):
                with self.assertRaises(GateError):
                    verify_version(tag, root)
