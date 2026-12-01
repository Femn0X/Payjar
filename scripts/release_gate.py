"""Fail-closed release readiness checks for an exact, reviewed main commit.

No releases are created here. The caller must separately authorize publication.
"""
from __future__ import annotations

import argparse
import json
import os
import re
import subprocess
import sys
import tomllib
from pathlib import Path

REQUIRED_WORKFLOWS = (
    "build.yml", "sdk-portability.yml", "sdk-wasi.yml", "sdk-wasm.yml",
    "sdk-native-bindings.yml", "pjpm.yml", "react-ide.yml", "foreign-bridge.yml",
)


class GateError(Exception):
    pass


def select_main_run(runs, sha, workflow):
    matching = [
        item for item in runs
        if item.get("head_sha") == sha and item.get("head_branch") == "main"
        and item.get("event") in {"push", "workflow_dispatch"}
    ]
    if not matching:
        raise GateError(f"{workflow}: no main CI run for exact commit {sha}")
    # Do not accept an older successful run if the latest run is failing or pending.
    latest = max(matching, key=lambda item: int(item["id"]))
    if latest.get("status") != "completed" or latest.get("conclusion") != "success":
        raise GateError(f"{workflow}: latest main run is {latest.get('status')}/{latest.get('conclusion')}")
    return int(latest["id"])


def verify_security(checks):
    scans = [check for check in checks if check.get("name") == "Perch Scan"
             and (check.get("app") or {}).get("slug") == "perchcode-bot"]
    if not scans:
        raise GateError("No Perch Scan from the expected GitHub app on this commit")
    latest = max(scans, key=lambda check: int(check["id"]))
    if latest.get("status") != "completed" or latest.get("conclusion") != "success":
        raise GateError("Latest Perch Scan has not passed")


def api(path):
    result = subprocess.run(["gh", "api", "--paginate", "--slurp", path],
                            check=True, capture_output=True, text=True, timeout=90)
    return json.loads(result.stdout)


def verify_version(tag, root=Path(".")):
    version = tomllib.loads((root / "Cargo.toml").read_text(encoding="utf-8"))["package"]["version"]
    if not re.fullmatch(r"v[0-9]+\.[0-9]+\.[0-9]+(?:-[0-9A-Za-z.-]+)?", tag) or tag != "v" + version:
        raise GateError(f"release tag must match Cargo package version v{version}")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--verify-version")
    parser.add_argument("--require-security", action="store_true")
    parser.add_argument("--write-runs", type=Path, help="Record verified CI run IDs after all checks pass")
    args = parser.parse_args()
    try:
        if args.verify_version is not None:
            verify_version(args.verify_version)
            print("Release tag matches Cargo version")
            return 0
        repo = os.environ["GITHUB_REPOSITORY"]
        sha = os.environ["GITHUB_SHA"]
        if not re.fullmatch(r"[A-Za-z0-9_.-]+/[A-Za-z0-9_.-]+", repo) or not re.fullmatch(r"[0-9a-f]{40}", sha):
            raise GateError("Invalid GitHub repository or commit")
        verified = {}
        for workflow in REQUIRED_WORKFLOWS:
            pages = api(f"repos/{repo}/actions/workflows/{workflow}/runs?head_sha={sha}&branch=main&per_page=100")
            run = select_main_run([item for page in pages for item in page["workflow_runs"]], sha, workflow)
            verified[workflow] = run
            print(f"{workflow}: verified run {run}")
        if args.require_security:
            pages = api(f"repos/{repo}/commits/{sha}/check-runs?filter=latest&per_page=100")
            verify_security([item for page in pages for item in page["check_runs"]])
            print("Perch security check passed")
        if args.write_runs is not None:
            args.write_runs.write_text(json.dumps({"repository": repo, "commit": sha, "runs": verified}, indent=2) + "\n", encoding="utf-8")
        print(f"Release readiness checks passed for {sha}")
        return 0
    except (GateError, KeyError, ValueError, OSError, subprocess.SubprocessError) as error:
        print(f"release blocked: {error}", file=sys.stderr)
        return 1


if __name__ == "__main__":
    raise SystemExit(main())
