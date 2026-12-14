"""Path tests for the manual-planning scripts. Run: python3 -m unittest discover manual-planning/tests"""

import contextlib
import importlib.util
import io
import os
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path
from unittest import mock

SCRIPTS = Path(__file__).resolve().parents[1] / "scripts"


def git(*args, cwd):
    return subprocess.run(["git", *args], cwd=cwd, check=True, capture_output=True, text=True).stdout


class ExcludeLocallyTest(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.repo = Path(tmp.name) / "repo"
        self.repo.mkdir()
        git("init", "-q", cwd=self.repo)
        git("-c", "user.name=t", "-c", "user.email=t@example.com", "commit", "-q", "--allow-empty", "-m", "init",
            cwd=self.repo)

    def check_excluded(self, cwd, *args):
        run = subprocess.run([sys.executable, str(SCRIPTS / "new-plan.py"), "Some work", "--exclude-locally", *args],
                             cwd=cwd, capture_output=True, text=True)
        self.assertEqual(run.returncode, 0, run.stderr)
        self.assertTrue(Path(run.stdout.strip()).is_file())
        self.assertEqual(git("status", "--porcelain", cwd=cwd), "")

    def test_main_checkout(self):
        self.check_excluded(self.repo)

    @unittest.skipUnless(os.name == "nt", "Windows path separators")
    def test_windows_directory_is_excluded(self):
        self.check_excluded(self.repo, "--dir", r"docs\other")

    def test_outside_git_stamps_untracked(self):
        run = subprocess.run([sys.executable, str(SCRIPTS / "new-plan.py"), "Some work", "--exclude-locally"],
                             cwd=self.repo.parent, capture_output=True, text=True)
        self.assertEqual(run.returncode, 0, run.stderr)
        self.assertIn("- Tracking: untracked\n", Path(run.stdout.strip()).read_text(encoding="utf-8"))

    def test_linked_worktree(self):
        worktree = self.repo.parent / "linked"
        git("worktree", "add", "-q", str(worktree), cwd=self.repo)
        self.check_excluded(worktree)


class DisplayPathTest(unittest.TestCase):
    def setUp(self):
        spec = importlib.util.spec_from_file_location("plan_status", SCRIPTS / "plan-status.py")
        self.mod = importlib.util.module_from_spec(spec)
        with mock.patch.object(sys, "path", [str(SCRIPTS), *sys.path]):
            spec.loader.exec_module(self.mod)

    def test_relative_when_possible(self):
        self.assertEqual(self.mod.display_path(os.path.abspath("plan.md")), "plan.md")

    def test_absolute_when_the_plan_is_on_another_drive(self):
        with tempfile.TemporaryDirectory() as tmp:
            run = subprocess.run([sys.executable, str(SCRIPTS / "new-plan.py"), "Some work"],
                                 cwd=tmp, capture_output=True, text=True, check=True)
            plan = Path(run.stdout.strip())
            output = io.StringIO()
            with mock.patch.object(self.mod.os.path, "relpath", side_effect=ValueError("different drive")):
                with contextlib.redirect_stdout(output):
                    result = self.mod.main([str(plan), "resume", "--state", "Started",
                                            "--next", "1", "--stop", "ask"])
            self.assertEqual(result, 0)
            self.assertIn(f"Continue {plan} from", output.getvalue())


if __name__ == "__main__":
    unittest.main()
