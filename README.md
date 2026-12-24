# xtop


[![Downloads](https://static.pepy.tech/badge/xtop)](https://pepy.tech/project/xtop)
![PyPI - Version](https://img.shields.io/pypi/v/xtop?label=version)

![Static Badge](https://img.shields.io/badge/Linux-blue)
![Static Badge](https://img.shields.io/badge/macOS-yellow)
![Static Badge](https://img.shields.io/badge/Windows-green)


xtop is a pure user-space command-line hardware monitoring tool for CPU, GPU, and NPU devices.
Its primary goal is to give cluster users an nvtop-like terminal experience that can be installed from a Python environment with `pip` or `pipx`, without requiring sudo or a system package manager.

![Native NVIDIA classic overview showing four simulated GPUs and current-user processes](docs/images/nvidia-classic.png)

## 0. Why this project
xtop is distributed as a Python package so cluster users can install it in their own environment. Platform wheels include the native NVIDIA and Raspberry Pi monitors alongside the Python dashboards.

## 1. Install
### 1.1 Install by pipx
**pipx** is an amazing tool to help you install and run applications written in Python. It is more like **brew** or **apt**. You can find more information about it here [pipx](https://github.com/pypa/pipx). **pipx** is available on almost all major platforms and is usually provided by the corresponding package manager. If you haven't used pipx before, you can refer to this [document](https://pipx.pypa.io/stable/installation/) to install it.

You can install **xtop** by the following command:
```shell
pipx install xtop
```

You can also install the package with `uv tool install xtop`. To try this branch before release, pass the path of a wheel for your OS and architecture to either installer.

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

On NVIDIA GPU systems, including Jetson, `xtop` and `xtop --gpu` open the native classic overview. Preview a Jetson Orin Nano on any supported platform with `xtop --mock-jetson`. Intel NPU sessions use their platform-specific backend.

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
* **GPU**: NVIDIA GPUs via NVML, Jetson Orin and earlier models via Linux kernel telemetry, and Jetson Thor via NVML.
* **NPU**: Intel NPUs
* **Raspberry Pi**: CPU dashboard for Raspberry Pi OS, initially targeting 64-bit ARM. The backend and TUI have been exercised with fixtures and an ARM64 Linux container. Physical-board verification is pending.

### 4.1 NVIDIA classic overview

At 80×24 or larger, the overview shows GPU cards at the top, the selected device's last 60 seconds of utilization, VRAM, power and temperature in the middle, and your GPU processes at the bottom. Switch cards to inspect an individual device. Smaller terminals show a compact summary. Live histories start with the first observation. Unsupported readings appear as `n/a`.

| Key | Action |
| --- | --- |
| `1`–`9`, `←` / `→`, `j` / `k` | Select a GPU. The arrows and letter keys cycle through all devices. |
| `g` / `d` / `p` | Open the overview, device details or the selected GPU's current-user processes. |
| `↑` / `↓`, `PgUp` / `PgDn`, `Home` / `End` | Select a process on the processes page to inspect its command. |
| `s` | Switch between Braille lines and block graphs. |
| `r` | Choose 0.5, 1, 2 or 5 seconds for sampling and rendering. Use the arrows, then `Enter` to apply or `Esc` to cancel. The default is 1 second. |
| `q` | Quit. |

Device details include driver and CUDA versions, compute capability, clocks, P-state, fan, PCIe link and throughput, ECC errors and performance limits where available. The process table covers compute, graphics and MPS clients owned by the account running xtop. On Windows WDDM, the driver can report a process without reporting its GPU memory allocation. The curses UI and CSV logging are available with `xtop --legacy -g` and `xtop --legacy -g --log`.

To verify live collection, run `xtop -g` alongside `nvidia-smi` on Linux or in Windows Terminal with an NVIDIA driver installed. Start a GPU workload under the same account, compare the utilization and VRAM readings, and check its PID on the `p` page.

#### Jetson

Jetson uses the same GPU cards, 60-second charts, details, process view and refresh menu. On Orin, Xavier and older supported boards, xtop reads the Tegra kernel's GPU load and clock, thermal zones, and available fan and power sensors. Board detection chooses the collector by hardware generation. This also keeps Orin on the kernel collector when it runs a newer JetPack release. [NVIDIA's CUDA for Tegra guide](https://docs.nvidia.com/cuda/cuda-for-tegra-appnote/index.html#cuda-features-not-supported-on-tegra)

The sysfs dashboard shows **system RAM** shared by the CPU, GPU and other clients. Used RAM is total minus `MemAvailable`. Power is labeled with its rail, such as `VDD_IN` for board input or `VDD_GPU_SOC` for the combined GPU and SoC supply. The board's `nvpmodel` mode appears separately when readable. The processes page identifies the current user's clients with open GPU device files. Those files identify clients without exposing per-process memory allocation.

On Thor, xtop reads GPU metrics and process allocations from NVML. When the integrated GPU reports no memory capacity at startup, the chart uses labeled system RAM for the session. Unavailable sensor values appear as `n/a`.

To validate a physical board, run `xtop --gpu` as a regular user on 64-bit Jetson Linux. On Orin, compare the load, temperature and matching named power rail with `tegrastats`, and check shared RAM against `/proc/meminfo`. On Thor, compare the supported GPU metrics with `nvidia-smi dmon`. Start a GPU workload under the same account and check its PID with `p`. The legacy curses dashboard is still available via `xtop --legacy -g`.

### 4.2 Raspberry Pi CPU dashboard

The classic overview shows a card for each CPU core above the CPU and memory history. Board details show CPU temperature, load averages and memory usage. The first utilization reading appears after two samples of `/proc/stat`. Temperature comes from the kernel's `cpu-thermal` zone when available.

Press `r` to choose a refresh interval of 0.5, 1, 2 or 5 seconds. Use the arrow keys and press `Enter` to apply or `Esc` to cancel. The interval controls live sampling and display updates for the current session. The default is one second, and the charts always cover the last 60 seconds. Press `q` to quit.

To check a physical board, run `xtop` as a normal user on 64-bit Raspberry Pi OS. Check the board name against `/proc/device-tree/model`, the load averages against `/proc/loadavg`, and the CPU meters in a second terminal under load.


## 5. Build from source
### 5.1 Build tools
Building from source requires Rust 1.88 or newer, Cargo, and the Python `build` frontend in the project virtual environment. The build backend uses setuptools-rust. A matching prebuilt wheel includes both compiled executables.

### 5.2 Build package
clone the project, and run:
```shell
.venv/bin/python -m build
```
After the build process, the source package and the binary whl package can be found in the dist folder.

To develop the native dashboard directly, run:

```shell
cargo test --locked --manifest-path native/Cargo.toml
cargo run --locked --manifest-path native/Cargo.toml --bin xtop-nvidia -- --mock
cargo run --locked --manifest-path native/Cargo.toml --bin xtop-rpi -- --mock
```

### 5.3 CI and releases

[CI](https://github.com/xiaoran007/xtop/actions/workflows/ci.yml) runs on every push to `main` and on demand from **Actions → CI → Run workflow**. It builds one source distribution, then builds and installs wheels from that archive on Linux x86-64 and ARM64 (glibc 2.28+), Windows x64 and macOS ARM64 (11+). It runs the Rust and Python suites, checks the installed commands and package metadata, and saves all five files in the `packages` artifact. CI has read-only repository access.

Before the first release, restrict the GitHub `pypi` environment to the `main` branch. In [PyPI's xtop publishing settings](https://pypi.org/manage/project/xtop/settings/publishing/), add a [GitHub Trusted Publisher](https://docs.pypi.org/trusted-publishers/adding-a-publisher/) with owner `xiaoran007`, repository `xtop`, workflow filename `release.yml` and environment `pypi`. The release workflow uses GitHub's short-lived identity. Its bot needs permission to push version commits to `main` and create tags.

1. Open **[Actions → Release](https://github.com/xiaoran007/xtop/actions/workflows/release.yml) → Run workflow**. Select `main` and enter a stable version such as `0.7.0`.
2. The workflow synchronizes the Python package, CLI, Cargo manifest and lockfile in one commit. It runs CI against that exact commit, tags it with the version number and uploads the checked packages to a draft GitHub Release.
3. The workflow publishes the same files to PyPI, verifies their SHA-256 digests, then makes the GitHub Release public.

Use **Re-run failed jobs** on the original run to resume a partial publication with the same files. If a build needs a code fix before tagging, merge the fix and run Release again with the same unpublished version.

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
