"""Launch the packaged native Raspberry Pi dashboard."""

import os
import subprocess
import sys
from importlib.metadata import PackageNotFoundError, distribution
from pathlib import Path


MODEL_PATH = Path("/proc/device-tree/model")


def is_raspberry_pi() -> bool:
    try:
        return MODEL_PATH.read_bytes().rstrip(b"\0 \t\r\n").startswith(b"Raspberry Pi ")
    except OSError:
        return False


def run_dashboard(mock: bool = False) -> None:
    # Wheel install records locate the binary even in pip --user and tool environments.
    try:
        entries = distribution("xtop").files or ()
    except PackageNotFoundError:
        entries = ()

    for entry in entries:
        if entry.name in ("xtop-rpi", "xtop-rpi.exe"):
            binary = Path(entry.locate()).resolve()
            args = [str(binary)]
            if mock:
                args.append("--mock")
            try:
                # Windows has no in-place exec. Wait for the TUI and return its status.
                if sys.platform == "win32":
                    raise SystemExit(subprocess.run(args).returncode)
                os.execv(binary, args)
            except OSError as exc:
                raise SystemExit(f"Could not launch the Raspberry Pi dashboard: {exc}") from None
            return

    raise SystemExit("The installed xtop package does not include xtop-rpi. Install a native xtop wheel for this platform.")
