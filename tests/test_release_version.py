import shutil
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path


ROOT = Path(__file__).resolve().parents[1]
FILES = ("pyproject.toml", "src/xtop/__init__.py", "native/Cargo.toml", "native/Cargo.lock")


class ReleaseVersionTests(unittest.TestCase):
    def setUp(self):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.root = Path(directory.name)
        for filename in (*FILES, "scripts/release_version.py"):
            target = self.root / filename
            target.parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(ROOT / filename, target)

    def run_tool(self, *args):
        return subprocess.run(
            [sys.executable, "scripts/release_version.py", "--", *args],
            cwd=self.root, capture_output=True, text=True,
        )

    def snapshot(self):
        return {name: (self.root / name).read_bytes() for name in FILES}

    def test_updates_only_the_project_versions_and_can_be_retried(self):
        current = self.run_tool().stdout.strip()
        target = "101.10.0"
        lock = self.root / "native/Cargo.lock"
        registry = f'[[package]]\nname = "xtop-rpi"\nversion = "{current}"\nsource = "registry+example"\n'
        lock.write_bytes(registry.encode() + lock.read_bytes())
        before = self.snapshot()
        result = self.run_tool(target)
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(result.stdout, target + "\n")
        after = self.snapshot()
        for name in FILES:
            self.assertEqual(after[name].count(target.encode()), 1)
            self.assertEqual(after[name].replace(target.encode(), current.encode()), before[name])
        self.assertTrue(after["native/Cargo.lock"].startswith(registry.encode()))
        self.assertEqual(self.run_tool().stdout, result.stdout)
        self.assertEqual(self.run_tool(target).stdout, result.stdout)
        self.assertEqual(self.snapshot(), after)

    def test_invalid_versions_and_downgrades_leave_files_untouched(self):
        before = self.snapshot()
        for invalid in ("", "0.0.0", "v1.0.0", "01.2.3", "1.2", "1.2.3rc1", "1.2.3\n", f"{2**64}.0.0"):
            with self.subTest(version=invalid):
                self.assertNotEqual(self.run_tool(invalid).returncode, 0)
        self.assertEqual(self.snapshot(), before)

    def test_rejects_a_mismatched_lockfile_before_writing(self):
        lock = self.root / "native/Cargo.lock"
        current = self.run_tool().stdout.strip()
        lock.write_bytes(lock.read_bytes().replace(current.encode(), b"0.0.0"))
        before = self.snapshot()
        self.assertIn("Version mismatch", self.run_tool("99.0.0").stderr)
        self.assertEqual(self.snapshot(), before)
