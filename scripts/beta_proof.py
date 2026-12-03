#!/usr/bin/env python3
"""Run locked native CLI contract checks; emit one JSON result on stdout."""

import json
from pathlib import Path
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[1]
CHECKS = ("beta_proof", "cli")
TIMEOUT_SECONDS = 600


def main():
    checks = []
    for suite in CHECKS:
        command = ["cargo", "test", "--locked", "-p", "stealth-cli", "--test", suite]
        try:
            result = subprocess.run(
                command,
                cwd=ROOT,
                stdout=sys.stderr,
                stderr=sys.stderr,
                timeout=TIMEOUT_SECONDS,
                check=False,
            )
            checks.append(
                {
                    "suite": suite,
                    "status": "pass" if result.returncode == 0 else "fail",
                    "exit_code": result.returncode,
                }
            )
        except (OSError, subprocess.TimeoutExpired) as error:
            checks.append({"suite": suite, "status": "error", "detail": str(error)})
    passed = all(check["status"] == "pass" for check in checks)
    print(
        json.dumps(
            {
                "schema_version": 1,
                "scope": "native-cli-contract",
                "status": "pass" if passed else "fail",
                "checks": checks,
            }
        )
    )
    return 0 if passed else 1


if __name__ == "__main__":
    raise SystemExit(main())
