"""Raspberry Pi board detection and native dashboard startup."""

from pathlib import Path

from .native import launch


MODEL_PATH = Path("/proc/device-tree/model")


def is_raspberry_pi() -> bool:
    try:
        return MODEL_PATH.read_bytes().rstrip(b"\0 \t\r\n").startswith(b"Raspberry Pi ")
    except OSError:
        return False


def run_dashboard(mock: bool = False) -> None:
    launch("xtop-rpi", mock)
