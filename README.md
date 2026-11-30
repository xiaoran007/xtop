# xtop


[![Downloads](https://static.pepy.tech/badge/xtop)](https://pepy.tech/project/xtop)
![PyPI - Version](https://img.shields.io/pypi/v/xtop?label=version)

![Static Badge](https://img.shields.io/badge/Linux-blue)
![Static Badge](https://img.shields.io/badge/macOS-yellow)
![Static Badge](https://img.shields.io/badge/Windows-green)


xtop is a pure user-space command-line hardware monitoring tool for CPU, GPU, and NPU devices.
Its primary goal is to give cluster users an nvtop-like terminal experience that can be installed from a Python environment with `pip` or `pipx`, without requiring sudo or a system package manager.

<!-- ![demo](https://files.catbox.moe/fb9ryz.jpg)
![demo](https://files.catbox.moe/ynikkp.png) -->
![demo](https://files.catbox.moe/50g3uh.png)

## 0. Why this project
xtop is distributed as a Python package so cluster users can install it in their own environment. Platform wheels include the native Raspberry Pi monitor alongside the existing Python dashboards.

## 1. Install
### 1.1 Install by pipx
**pipx** is an amazing tool to help you install and run applications written in Python. It is more like **brew** or **apt**. You can find more information about it here [pipx](https://github.com/pypa/pipx). **pipx** is available on almost all major platforms and is usually provided by the corresponding package manager. If you haven't used pipx before, you can refer to this [document](https://pipx.pypa.io/stable/installation/) to install it.

You can install **xtop** by the following command:
```shell
pipx install xtop
```

You can also install the package with `uv tool install xtop`. To try the Raspberry Pi dashboard from this branch before release, pass the path of a wheel for your OS and architecture to either installer.

### 1.2 Install by pip
In any case, pip is always available, so if you can't install this program using **pipx**, you can install **xtop** by the following command:
```shell
pip install xtop
```
To upgrade **xtop**:
```shell
pip install xtop -U
# or
pip install xtop --upgrade
```

Please note that the command line entry for **xtop** is created by pip, and depending on the user, this entry may not in the __system PATH__. If you encounter this problem, pip will give you a prompt, follow the prompts to add entry to the __system PATH__.





## 2. Usage
### Use as a command line tool
You can use this tool directly from the command line with the following command, just like other programs.
```shell
xtop [Options]
```
For example, use `-n` to open the NPU view:
```shell
xtop -n
```
Open the default dashboard for this machine:
```shell
xtop
```
Use the GPU view explicitly:
```shell
xtop -g
```
`--tui` is still accepted as a compatibility alias for the default interface:
```shell
xtop --tui
```
Use the legacy curses UI explicitly:
```shell
xtop --legacy -g
```
Enable legacy CSV logging:
```shell
xtop --legacy -g --log
```
Use simulated Nvidia GPU data for local UI development or demos:
```shell
xtop --mock-gpu
```

On Raspberry Pi OS, `xtop` opens the native CPU dashboard. Preview it with simulated Pi data on a development machine:

```shell
xtop --mock-rpi
```

The Textual UI loads hardware backends lazily, so a missing GPU or NPU dependency will not block unrelated startup paths.
On Linux and Windows with Nvidia GPUs, the Textual TUI prioritizes the main deep-learning workflow:

* current-user GPU processes
* GPU clocks, P-State and PCIe throughput
* a multi-GPU overview with selected-device details
* terminal-size-aware layout that compresses or expands sections automatically

For more command line flags, see:
```shell
xtop -h
```

Please note that the command line entry for __xtop__ is created by pip, and depending on the user, this entry may not in the __system PATH__. If you encounter this problem, pip will give you a prompt, follow the prompts to add entry to the __system PATH__.

More functionalities are under development.

## 3. Supported (Tested) OS
* Linux (GPU and Intel NPU)
* Windows (Only Nvidia GPU)
* **NVIDIA Jetson** devices (Linux-based)
* Apple Silicon Devices (application startup supported; CPU telemetry pending)

## 4. Supported Hardware
* **GPU**: NVIDIA GPUs (via NVML), NVIDIA Jetson devices (direct sysfs for JetPack 6 and older, NVML for JetPack 7 and newer)
* **NPU**: Intel NPUs
* **Raspberry Pi**: CPU dashboard for Raspberry Pi OS, initially targeting 64-bit ARM. The backend and TUI have been exercised with fixtures and an ARM64 Linux container. Physical-board verification is pending.

### 4.1 Nvidia Textual TUI focus
The main Textual TUI path is optimized around **Linux / Windows + Nvidia GPU** monitoring in normal user space. In that path, xtop focuses on:

* device-level status such as utilization, memory, power, temperature, clocks and PCIe throughput
* current-user GPU process visibility for training and inference workloads
* a multi-GPU overview plus selected-device details
* responsive layouts that adapt to narrow and wide terminals

The Textual UI is the default GPU interface. The older curses UI remains available with `--legacy` for compatibility.

### 4.2 Raspberry Pi CPU dashboard

The classic overview shows a card for each CPU core above the CPU and memory history. Board details show CPU temperature, load averages and memory usage. The first utilization reading appears after two samples of `/proc/stat`. Temperature comes from the kernel's `cpu-thermal` zone when available.

Press `r` to choose a refresh interval of 0.5, 1, 2 or 5 seconds. Use the arrow keys and press `Enter` to apply or `Esc` to cancel. The interval controls live sampling and display updates for the current session. The default is one second, and the charts always cover the last 60 seconds. Press `q` to quit.

To check a physical board, run `xtop` as a normal user on 64-bit Raspberry Pi OS. Check the board name against `/proc/device-tree/model`, the load averages against `/proc/loadavg`, and the CPU meters in a second terminal under load.


## 5. Build from source
### 5.1 Build tools
Building from source requires Rust 1.88 or newer, Cargo, and the Python `build` frontend in the project virtual environment. The build backend uses setuptools-rust. A matching prebuilt wheel includes the compiled executable.

### 5.2 Build package
clone the project, and run:
```shell
.venv/bin/python -m build
```
After the build process, the source package and the binary whl package can be found in the dist folder.

To develop the native dashboard directly, run:

```shell
cargo test --locked --manifest-path native/Cargo.toml
cargo run --locked --manifest-path native/Cargo.toml -- --mock
```

## 6. Important Note
### 6.1 Important note about Windows
Python standard package **curses** does not support Windows, so we need **windows-curses** to run **xtop** on Windows. This package should be installed automatically when you install **xtop**. If you encounter any problems, you can install it manually by the following command:

```shell
pip install windows-curses
```


### 6.2 Important note about debian 12:
If you use system pip to install **xtop**, you will encounter this problem on debian12 and some related distributions (like Ubuntu 24.04):
```text
error: externally-managed-environment

× This environment is externally managed
╰─> To install Python packages system-wide, try apt install
    python3-xyz, where xyz is the package you are trying to
    install.
    
    If you wish to install a non-Debian-packaged Python package,
    create a virtual environment using python3 -m venv path/to/venv.
    Then use path/to/venv/bin/python and path/to/venv/bin/pip. Make
    sure you have python3-full installed.
    
    For more information visit http://rptl.io/venv

note: If you believe this is a mistake, please contact your Python installation or OS distribution provider. You can override this, at the risk of breaking your Python installation or OS, by passing --break-system-packages.
hint: See PEP 668 for the detailed specification.
```
This is due to the fact that system Python is not supposed to be managed by pip. You can simply use **pipx** to install **xtop**. Or you can use a virtual environment (venv), conda environment or force remove this restriction (not recommended).
