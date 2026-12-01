import unittest
from unittest.mock import patch

from xtop import __main__ as cli, native


class NativeNvidiaTests(unittest.TestCase):
    def test_linux_and_windows_use_packaged_dashboard(self):
        for os_name in ("linux", "windows"):
            with patch.object(cli, "getOS", return_value=os_name), \
                 patch("xtop.raspberry_pi.is_raspberry_pi", return_value=False), \
                 patch("xtop.backend.gpu.jetson_platform.is_jetson_device", return_value=False), \
                 patch.object(native, "launch") as launch:
                for args in ([], ["--gpu"], ["--tui"]):
                    with self.subTest(os=os_name, args=args):
                        cli.main(args)
                        launch.assert_called_once_with("xtop-nvidia", mock=False)
                        launch.reset_mock()

    def test_mock_bypasses_board_and_driver_detection(self):
        for os_name in ("macos", "linux", "windows"):
            with patch.object(cli, "getOS", return_value=os_name), \
                 patch("xtop.backend.gpu.jetson_platform.is_jetson_device") as jetson, \
                 patch("xtop.raspberry_pi.is_raspberry_pi") as pi, \
                 patch.object(native, "launch") as launch:
                cli.main(["--mock-gpu"])
                launch.assert_called_once_with("xtop-nvidia", mock=True)
                jetson.assert_not_called()
                pi.assert_not_called()

    def test_jetson_live_uses_native_linux_device_detection(self):
        for args in ([], ["--tui"], ["-g"]):
            with patch.object(cli, "getOS", return_value="linux"), \
                 patch("xtop.raspberry_pi.is_raspberry_pi", return_value=False), \
                 patch("xtop.backend.gpu.jetson_platform.is_jetson_device", return_value=True) as legacy_detection, \
                 patch.object(native, "launch") as launch, patch.object(cli, "run_tui") as textual:
                cli.main(args)
                launch.assert_called_once_with("xtop-nvidia", mock=False)
                legacy_detection.assert_not_called()
                textual.assert_not_called()

    def test_jetson_preview_needs_no_hardware_and_rejects_conflicting_modes(self):
        for os_name in ("linux", "windows", "macos"):
            with patch.object(cli, "getOS", return_value=os_name), patch.object(native, "launch") as launch:
                cli.main(["--gpu", "--mock-jetson"])
                launch.assert_called_once_with("xtop-nvidia", options=("--mock-jetson",))
        for flag in ("--npu", "--log", "--legacy", "--mock-rpi", "--mock-gpu"):
            with patch("sys.stderr"), self.assertRaises(SystemExit) as error:
                cli.main(["--mock-jetson", flag])
            self.assertEqual(error.exception.code, 2)

    def test_npu_and_macos_keep_existing_routes(self):
        for os_name, args in (("linux", ["-n"]), ("macos", [])):
            with patch.object(cli, "getOS", return_value=os_name), \
                 patch("xtop.backend.gpu.jetson_platform.is_jetson_device", return_value=True), \
                 patch.object(native, "launch") as launch, patch.object(cli, "run_tui") as textual:
                cli.main(args)
                textual.assert_called_once()
                launch.assert_not_called()
