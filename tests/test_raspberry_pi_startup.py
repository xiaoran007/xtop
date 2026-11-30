from contextlib import redirect_stderr
from importlib.metadata import PathDistribution
from io import StringIO
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from unittest.mock import patch

from xtop import __main__ as cli, raspberry_pi


class RaspberryPiStartupTests(unittest.TestCase):
    def test_linux_board_detection(self):
        with TemporaryDirectory() as directory:
            model = Path(directory) / "model"
            with patch.object(raspberry_pi, "MODEL_PATH", model):
                self.assertFalse(raspberry_pi.is_raspberry_pi())
                for label, expected in (
                    (b"Raspberry Pi 5 Model B Rev 1.0\x00", True),
                    (b"Raspberry Pi Compute Module 4 Rev 1.1\n", True),
                    (b"NVIDIA Jetson Orin Nano\x00", False),
                ):
                    with self.subTest(label=label):
                        model.write_bytes(label)
                        self.assertEqual(raspberry_pi.is_raspberry_pi(), expected)

    def test_pi_defaults_to_native_dashboard(self):
        with patch.object(cli, "getOS", return_value="linux"), \
             patch.object(raspberry_pi, "is_raspberry_pi", return_value=True), \
             patch.object(raspberry_pi, "run_dashboard") as launch, \
             patch.object(cli, "run_tui") as textual:
            for flags in ([], ["--tui"]):
                with self.subTest(flags=flags):
                    cli.main(flags)
                    launch.assert_called_once_with()
                    launch.reset_mock()
            textual.assert_not_called()

    def test_existing_targets_preserve_their_dispatch(self):
        with patch.object(cli, "getOS", return_value="linux"), \
             patch.object(raspberry_pi, "is_raspberry_pi") as detect, \
             patch.object(cli, "run_tui") as textual, \
             patch.object(cli, "run_gpu_curses") as legacy:
            for flags in (["--gpu"], ["--npu"], ["--mock-gpu"]):
                with self.subTest(flags=flags):
                    cli.main(flags)
                    textual.assert_called_once()
                    textual.reset_mock()
            cli.main(["--legacy", "--gpu", "--log"])
            legacy.assert_called_once_with(True)
            detect.assert_not_called()
            detect.return_value = False
            cli.main([])
            textual.assert_called_once()

    def test_mock_pi_works_on_all_platforms_without_board_detection(self):
        with patch.object(raspberry_pi, "run_dashboard") as launch, \
             patch.object(raspberry_pi, "is_raspberry_pi") as detect:
            for platform in ("linux", "windows", "macos"):
                with self.subTest(platform=platform), patch.object(cli, "getOS", return_value=platform):
                    cli.main(["--mock-rpi", "--tui"])
                    launch.assert_called_once_with(mock=True)
                    launch.reset_mock()
            detect.assert_not_called()

    def test_mock_pi_rejects_incompatible_options(self):
        for option in ("--gpu", "--npu", "--mock-gpu", "--legacy", "--log"):
            with self.subTest(option=option), redirect_stderr(StringIO()) as error:
                with self.assertRaises(SystemExit) as raised:
                    cli.main(["--mock-rpi", option])
                self.assertEqual(raised.exception.code, 2)
                self.assertIn("--mock-rpi cannot be combined", error.getvalue())

    def test_launch_uses_the_binary_from_the_installed_distribution(self):
        with TemporaryDirectory() as directory:
            root = Path(directory)
            metadata = root / "site-packages" / "xtop-0.6.1.dist-info"
            metadata.mkdir(parents=True)
            (root / "bin").mkdir()
            dist = PathDistribution(metadata)
            with patch.object(raspberry_pi, "distribution", return_value=dist), \
                 patch.object(raspberry_pi.os, "execv") as execv, \
                 patch.object(raspberry_pi.sys, "platform", "linux"):
                (metadata / "RECORD").write_text("../bin/xtop-rpi,,\n")
                binary = (root / "bin" / "xtop-rpi").resolve()
                binary.touch()
                raspberry_pi.run_dashboard(mock=True)
                execv.assert_called_once_with(binary, [str(binary), "--mock"])
                execv.side_effect = FileNotFoundError("binary missing")
                with self.assertRaisesRegex(SystemExit, "Could not launch.*binary missing"):
                    raspberry_pi.run_dashboard()
                (metadata / "RECORD").write_text("xtop/__main__.py,,\n")
                with self.assertRaisesRegex(SystemExit, "does not include xtop-rpi"):
                    raspberry_pi.run_dashboard()

    def test_windows_waits_for_the_executable_and_returns_its_status(self):
        with TemporaryDirectory(prefix="xtop windows ") as directory:
            root = Path(directory)
            metadata = root / "site-packages" / "xtop-0.6.1.dist-info"
            metadata.mkdir(parents=True)
            binary = (root / "Scripts" / "xtop-rpi.exe").resolve()
            binary.parent.mkdir()
            binary.touch()
            (metadata / "RECORD").write_text("../Scripts/xtop-rpi.exe,,\n")
            with patch.object(raspberry_pi, "distribution", return_value=PathDistribution(metadata)), \
                 patch.object(raspberry_pi.sys, "platform", "win32"), \
                 patch.object(raspberry_pi.subprocess, "run") as run:
                run.return_value.returncode = 7
                with self.assertRaises(SystemExit) as raised:
                    raspberry_pi.run_dashboard(mock=True)
                self.assertEqual(raised.exception.code, 7)
                run.assert_called_once_with([str(binary), "--mock"])
                run.side_effect = PermissionError("access denied")
                with self.assertRaisesRegex(SystemExit, "Could not launch.*access denied"):
                    raspberry_pi.run_dashboard(mock=True)


if __name__ == "__main__":
    unittest.main()
