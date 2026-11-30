"""Identify Jetson before importing hardware collectors."""

import os


def is_jetson_device() -> bool:
    """Detect whether the current device is a Jetson device."""
    if os.path.exists("/etc/nv_tegra_release"):
        return True

    if os.path.exists("/proc/device-tree/model"):
        try:
            with open("/proc/device-tree/model", "r") as file:
                model = file.read().lower()
        except OSError:
            return False
        return "jetson" in model or ("nvidia" in model and "tegra" in model)

    return False
