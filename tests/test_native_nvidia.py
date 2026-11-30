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

    def test_jetson_npu_and_macos_keep_existing_routes(self):
        for os_name, args in (("linux", ["-g"]), ("linux", ["-n"]), ("macos", [])):
            with patch.object(cli, "getOS", return_value=os_name), \
                 patch("xtop.backend.gpu.jetson_platform.is_jetson_device", return_value=True), \
                 patch.object(native, "launch") as launch, patch.object(cli, "run_tui") as textual:
                cli.main(args)
                textual.assert_called_once()
                launch.assert_not_called()
