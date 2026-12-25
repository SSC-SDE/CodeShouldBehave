#!/usr/bin/env python3
"""Materialize a deterministic synthetic GitHub-App canary repository offline."""

import argparse
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[1]
FIXTURE = ROOT / "fixtures" / "canary"
REPO_NAME = "csb-public-canary"
BASE_SOURCE = """//! Synthetic fixture baseline; the normal PR fixes this exact behavior.\n\n/// Returns whether an order may advance to fulfillment.\npub fn order_is_ready(paid: bool, _inventory_reserved: bool) -> bool {\n    paid\n}\n"""
BASE_TEST = """use csb_public_canary::order_is_ready;\n\n#[test]\nfn paid_orders_are_ready_in_baseline() {\n    assert!(order_is_ready(true, false));\n    assert!(!order_is_ready(false, true));\n}\n"""


def git(path, *args, identity=None):
    env = {
        "PATH": os.defpath if "PATH" not in os.environ else os.environ["PATH"],
        "GIT_CONFIG_NOSYSTEM": "1",
        "GIT_CONFIG_GLOBAL": os.devnull,
        "GIT_ALLOW_PROTOCOL": "",
        "GIT_TERMINAL_PROMPT": "0",
        "LC_ALL": "C",
    }
    if "SystemRoot" in os.environ:
        env["SystemRoot"] = os.environ["SystemRoot"]
    if identity:
        env.update(identity)
    return subprocess.run(
        ["git", "-c", "core.hooksPath=" + os.devnull, "-c", "commit.gpgsign=false",
         "-C", str(path), *args],
        check=True, text=True, env=env, timeout=20,
        stdout=subprocess.PIPE, stderr=subprocess.PIPE,
    ).stdout.strip()


def source_pins():
    pins = {}
    for path in sorted(FIXTURE.rglob("*")):
        if path.is_file():
            relative = path.relative_to(FIXTURE).as_posix()
            pins[relative] = hashlib.sha256(path.read_bytes()).hexdigest()
    return pins


def commit(path, subject, date):
    identity = {
        "GIT_AUTHOR_NAME": "Synthetic Canary Fixture",
        "GIT_AUTHOR_EMAIL": "fixture.invalid@example.invalid",
        "GIT_COMMITTER_NAME": "Synthetic Canary Fixture",
        "GIT_COMMITTER_EMAIL": "fixture.invalid@example.invalid",
        "GIT_AUTHOR_DATE": date,
        "GIT_COMMITTER_DATE": date,
    }
    git(path, "add", "--all")
    git(path, "commit", "--quiet", "-m", subject, identity=identity)
    return git(path, "rev-parse", "HEAD")


def materialize(destination):
    destination = Path(destination).expanduser()
    if destination.is_symlink():
        raise FileExistsError("destination already exists: " + str(destination))
    destination = destination.resolve()
    if destination == ROOT or ROOT in destination.parents:
        raise RuntimeError("destination must be outside the CodeShouldBehave checkout")
    if destination.exists():
        raise FileExistsError("destination already exists: " + str(destination))
    if not shutil.which("git"):
        raise RuntimeError("Git executable is required; no repository was created")
    pins = source_pins()
    destination.mkdir(parents=True)
    try:
        for path in sorted(FIXTURE.rglob("*")):
            if path.is_file():
                target = destination / path.relative_to(FIXTURE)
                target.parent.mkdir(parents=True, exist_ok=True)
                shutil.copyfile(path, target)

        git(destination, "init", "--quiet", "--initial-branch=main", "--object-format=sha1", "--template=")

        (destination / "src" / "lib.rs").write_text(BASE_SOURCE, encoding="utf-8")
        (destination / "tests" / "order.rs").write_text(BASE_TEST, encoding="utf-8")
        base = commit(destination, "Synthetic baseline", "2026-01-01T00:00:00+00:00")

        refs = {"main": base}
        normal_branch = "canary/pr-101-normal"
        git(destination, "switch", "--quiet", "-c", normal_branch)
        shutil.copyfile(FIXTURE / "src" / "lib.rs", destination / "src" / "lib.rs")
        shutil.copyfile(FIXTURE / "tests" / "order.rs", destination / "tests" / "order.rs")
        refs[normal_branch] = commit(
            destination, "Require payment and reserved inventory", "2026-01-02T00:00:00+00:00"
        )
        for branch in ("canary/pr-102-draft", "canary/pr-103-fork", "canary/pr-105-private-denied"):
            git(destination, "branch", branch, normal_branch)
            refs[branch] = refs[normal_branch]
        newer = "canary/pr-104-newer"
        git(destination, "switch", "--quiet", "-c", newer)
        with (destination / "src" / "lib.rs").open("a", encoding="utf-8") as source:
            source.write("\n// Synthetic second push; the established readiness contract is unchanged.\n")
        refs[newer] = commit(destination, "Advance the synthetic PR head", "2026-01-03T00:00:00+00:00")
        git(destination, "switch", "--quiet", "main")
        git(destination, "fsck", "--strict", "--no-reflogs")
        receipt = destination / ".git" / "csb-fixture"
        receipt.mkdir()
        (receipt / "CANARY-SHA256SUMS").write_text(
            "".join("{}  {}\n".format(digest, name) for name, digest in sorted(pins.items())),
            encoding="utf-8",
        )
        manifest = {
            "format": "csb-public-canary-local-v1",
            "repository": "SSC-SDE/" + REPO_NAME,
            "synthetic_only": True,
            "offline_materialization": True,
            "git_remote_count": 0,
            "source_sha256": pins,
            "refs": refs,
            "normal_change": {
                "ref": normal_branch,
                "claim": "order_is_ready(paid, inventory_reserved) is true iff both values are true",
                "test": "readiness_requires_payment_and_reserved_inventory",
            },
            "warning": "Local qualification only; no GitHub, hosting, security, or marketplace evidence.",
        }
        (receipt / "canary-manifest.json").write_text(
            json.dumps(manifest, indent=2, sort_keys=True) + "\n", encoding="utf-8"
        )
        return destination, manifest
    except Exception:
        shutil.rmtree(destination, ignore_errors=True)
        raise


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("destination", type=Path, help="new, non-existing output directory")
    args = parser.parse_args(argv)
    try:
        path, manifest = materialize(args.destination)
    except (OSError, RuntimeError, subprocess.SubprocessError) as error:
        print("canary preparation failed: {}".format(error), file=sys.stderr)
        return 2
    print("Created synthetic local repository: {}".format(path))
    print("main: {}".format(manifest["refs"]["main"]))
    print("normal PR ref: {}".format(manifest["refs"]["canary/pr-101-normal"]))
    print("No remote configured; no GitHub or PR action performed.")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
