import argparse
import sys

from . import __version__
from .xtopUtil import getOS


def resolve_tui_targets(os_name, args):
    """Resolve which monitors the Textual TUI should request."""
    if args.gpu or getattr(args, "mock_gpu", False):
        return True, False, False
    if args.npu:
        return False, False, True
    if os_name == "macos":
        return False, True, False
    return True, False, False


def run_tui(args):
    """Run the modern Textual UI with platform-aware defaults."""
    from .frontend.tui import XtopTUI

    enable_gpu, enable_cpu, enable_npu = resolve_tui_targets(getOS(), args)
    app = XtopTUI(
        enable_gpu=enable_gpu,
        enable_cpu=enable_cpu,
        enable_npu=enable_npu,
        use_mock_gpu=args.mock_gpu,
    )
    app.run()


def run_gpu_curses(enable_log):
    """Run the legacy curses GPU UI with Jetson detection."""
    import curses

    try:
        from .backend.gpu.jetson import JetsonGPU

        if JetsonGPU.is_jetson_device():
            from .frontend.gpu import GPU_UI_Jetson

            curses.wrapper(GPU_UI_Jetson, enable_log)
            return
    except ImportError:
        pass

    try:
        from .frontend.gpu import GPU_UI

        curses.wrapper(GPU_UI, enable_log)
    except ImportError as exc:
        print(f"GPU monitoring is unavailable on this system: {exc}")
        sys.exit(1)


def run_npu_curses(enable_log):
    """Run the legacy curses NPU UI."""
    import curses

    try:
        from .frontend.npu import NPU_UI

        curses.wrapper(NPU_UI, enable_log)
    except ImportError as exc:
        print(f"NPU monitoring is unavailable on this system: {exc}")
        sys.exit(1)


def build_arg_parser():
    """Build the xtop command-line parser."""
    parser = argparse.ArgumentParser(prog="xtop", description="xpu Performance Monitor")
    parser.add_argument("-g", "--gpu", action="store_true", help="Monitoring the GPU")
    parser.add_argument("-n", "--npu", action="store_true", help="Monitoring the NPU (Not available on Windows)")
    parser.add_argument("-l", "--log", action="store_true", help="Create a log file with the legacy curses UI")
    parser.add_argument("-t", "--tui", action="store_true", help="Use the default dashboard for this platform")
    parser.add_argument("--legacy", action="store_true", help="Use the legacy curses UI")
    parser.add_argument("--mock-gpu", action="store_true", help="Use simulated Nvidia GPU data for TUI development")
    parser.add_argument("--mock-jetson", action="store_true", help="Preview the native Jetson GPU dashboard with simulated data")
    parser.add_argument("--mock-rpi", action="store_true", help="Preview the native Raspberry Pi dashboard with simulated data")
    parser.add_argument("-v", "--version", action="version", version=f"xtop version: {__version__}")
    return parser


def main(argv=None):
    os_name = getOS()
    if os_name not in ["linux", "windows", "macos"]:
        print(f"Only Linux, Windows, and macOS is supported for now. Current OS: {os_name}")
        return

    parser = build_arg_parser()
    args = parser.parse_args(argv)

    if args.mock_jetson:
        if args.mock_gpu or args.mock_rpi or args.legacy or args.log or args.npu:
            parser.error("--mock-jetson cannot be combined with --mock-gpu, --mock-rpi, --legacy, --log, or --npu")
        from .native import launch

        launch("xtop-nvidia", options=("--mock-jetson",))
        return

    if args.mock_rpi:
        if args.gpu or args.npu or args.mock_gpu or args.legacy or args.log:
            parser.error("--mock-rpi cannot be combined with --gpu, --npu, --mock-gpu, --legacy, or --log")
        from .raspberry_pi import run_dashboard

        run_dashboard(mock=True)
        return

    if args.mock_gpu and args.npu:
        print("--mock-gpu cannot be combined with --npu.")
        sys.exit(2)

    if args.legacy:
        if args.mock_gpu:
            print("--mock-gpu is only available with the native NVIDIA dashboard.")
            sys.exit(2)
        if args.gpu:
            run_gpu_curses(args.log)
        elif args.npu:
            if os_name == "windows":
                print("NPU is not supported on Windows.")
                sys.exit(1)
            run_npu_curses(args.log)
        else:
            parser.print_help()
        return

    if args.log:
        print("--log is only supported with --legacy for now.")
        sys.exit(2)

    if os_name == "linux" and not (args.gpu or args.npu or args.mock_gpu):
        from .raspberry_pi import is_raspberry_pi, run_dashboard

        if is_raspberry_pi():
            run_dashboard()
            return

    if args.mock_gpu or (os_name in ("linux", "windows") and (args.gpu or not args.npu)):
        from .native import launch

        launch("xtop-nvidia", mock=args.mock_gpu)
        return

    try:
        run_tui(args)
    except ImportError as e:
        print(e)
        sys.exit(1)


if __name__ == "__main__":
    main()
