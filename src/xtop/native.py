"""Launch a native dashboard shipped in the xtop wheel."""

import os
import subprocess
import sys
from importlib.metadata import PackageNotFoundError, distribution
from pathlib import Path


def launch(binary_name: str, mock: bool = False, *, options: tuple[str, ...] = ()) -> None:
    # Wheel install records locate the binary even in pip --user and tool environments.
    try:
        entries = distribution("xtop").files or ()
    except PackageNotFoundError:
        entries = ()

    for entry in entries:
        if entry.name in (binary_name, binary_name + ".exe"):
            binary = Path(entry.locate()).resolve()
            args = [str(binary), *options]
            if mock:
                args.append("--mock")
            try:
                # Windows has no in-place exec. Wait for the TUI and return its status.
                if sys.platform == "win32":
                    raise SystemExit(subprocess.run(args).returncode)
                os.execv(binary, args)
            except OSError as exc:
                raise SystemExit(f"Could not launch {binary_name}: {exc}") from None
            return

    raise SystemExit(f"The installed xtop package does not include {binary_name}. Install a native xtop wheel for this platform.")
