import importlib.util
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import patch

ROOT = Path(__file__).resolve().parents[1]
SCRIPT = ROOT / "scripts" / "prepare_public_canary.py"
SPEC = importlib.util.spec_from_file_location("prepare_public_canary", SCRIPT)
canary = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(canary)


class PublicCanaryPreparationTests(unittest.TestCase):
    def test_materializes_pinned_synthetic_repo_and_local_scenario_refs(self):
        with tempfile.TemporaryDirectory(prefix="csb-public-canary-test-") as temporary:
            destination = Path(temporary) / "synthetic-repo"
            path, manifest = canary.materialize(destination)
            self.assertEqual(path, destination.resolve())
            self.assertTrue(manifest["synthetic_only"])
            self.assertEqual(manifest["git_remote_count"], 0)
            self.assertEqual(canary.git(path, "remote"), "")
            self.assertEqual(canary.git(path, "branch", "--show-current"), "main")
            self.assertEqual(set(manifest["refs"]), {
                "main", "canary/pr-101-normal", "canary/pr-102-draft",
                "canary/pr-103-fork", "canary/pr-104-newer",
                "canary/pr-105-private-denied",
            })
            tips = manifest["refs"]
            self.assertTrue(all(tip != tips["main"] for ref, tip in tips.items() if ref != "main"))
            self.assertEqual(canary.git(path, "rev-parse", "canary/pr-104-newer^"),
                             tips["canary/pr-101-normal"])
            self.assertEqual(canary.git(path, "status", "--porcelain"), "")
            self.assertTrue((path / "scenarios" / "private.json").is_file())
            self.assertFalse(list((path / ".github").glob("workflows/**")) if (path / ".github").exists() else False)
            expected_sums = "".join(
                "{}  {}\n".format(digest, name)
                for name, digest in sorted(manifest["source_sha256"].items())
            )
            self.assertEqual((path / ".git/csb-fixture/CANARY-SHA256SUMS").read_text(), expected_sums)
            branch_source = canary.git(path, "show", "canary/pr-101-normal:src/lib.rs")
            self.assertIn("paid && inventory_reserved", branch_source)
            self.assertIn("readiness_requires_payment_and_reserved_inventory", canary.git(
                path, "show", "canary/pr-101-normal:tests/order.rs"
            ))

    def test_materialization_is_deterministic_and_refuses_existing_destination(self):
        with tempfile.TemporaryDirectory(prefix="csb-public-canary-test-") as temporary:
            first = Path(temporary) / "first"
            second = Path(temporary) / "second"
            _, one = canary.materialize(first)
            _, two = canary.materialize(second)
            self.assertEqual(one["refs"], two["refs"])
            self.assertEqual(one["source_sha256"], two["source_sha256"])
            with self.assertRaises(FileExistsError):
                canary.materialize(first)

    def test_ignores_inherited_git_checkout_and_hook_settings(self):
        with tempfile.TemporaryDirectory(prefix="csb-public-canary-test-") as temporary:
            target = Path(temporary) / "own"
            with patch.dict(os.environ, GIT_DIR=str(Path(temporary) / "wrong"),
                            GIT_CONFIG_COUNT="1", GIT_CONFIG_KEY_0="core.hooksPath",
                            GIT_CONFIG_VALUE_0=str(Path(temporary) / "hooks")):
                canary.materialize(target)
            self.assertTrue((target / ".git" / "HEAD").is_file())
            self.assertFalse((Path(temporary) / "wrong").exists())

    def test_refuses_materialization_inside_source_checkout(self):
        with self.assertRaisesRegex(RuntimeError, "outside the CodeShouldBehave checkout"):
            canary.materialize(ROOT / "fixtures" / "canary-output-must-not-exist")

    def test_cli_help_and_existing_destination_error(self):
        help_result = subprocess.run(
            [sys.executable, str(SCRIPT), "--help"], check=True, text=True,
            stdout=subprocess.PIPE, stderr=subprocess.PIPE,
        )
        self.assertIn("new, non-existing output directory", help_result.stdout)
        with tempfile.TemporaryDirectory(prefix="csb-public-canary-test-") as temporary:
            existing = Path(temporary) / "existing"
            existing.mkdir()
            result = subprocess.run(
                [sys.executable, str(SCRIPT), str(existing)], text=True,
                stdout=subprocess.PIPE, stderr=subprocess.PIPE,
            )
            self.assertEqual(result.returncode, 2)
            self.assertIn("destination already exists", result.stderr)
            self.assertEqual(list(existing.iterdir()), [])

    def test_cli_does_not_create_repository_history_inside_checkout(self):
        result = subprocess.run(
            [sys.executable, str(SCRIPT), str(ROOT / "fixtures" / "canary-output-must-not-exist")],
            text=True, stdout=subprocess.PIPE, stderr=subprocess.PIPE,
        )
        self.assertEqual(result.returncode, 2)
        self.assertIn("outside the CodeShouldBehave checkout", result.stderr)
        self.assertFalse((ROOT / "fixtures" / "canary-output-must-not-exist").exists())


if __name__ == "__main__":
    unittest.main()
