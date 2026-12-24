use super::*;
use std::sync::atomic::{AtomicUsize, Ordering};

struct Board(PathBuf);

impl Board {
    fn new() -> Self {
        static ID: AtomicUsize = AtomicUsize::new(0);
        let dir = std::env::temp_dir().join(format!(
            "xtop-jetson-{}-{}",
            std::process::id(),
            ID.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&dir).unwrap();
        Self(dir)
    }

    fn write(&self, name: &str, text: &str) {
        let path = self.0.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    fn collector(&self) -> Collector {
        Collector::from_root(&self.0, 1000).unwrap()
    }
}

impl Drop for Board {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}

#[test]
fn orin_reads_live_gpu_load_shared_ram_and_labelled_combined_rail() {
    let board = Board::new();
    for (file, data) in [
        ("proc/device-tree/model", "NVIDIA Jetson Orin Nano\0"),
        (
            "etc/nv_tegra_release",
            "# R36 (release), REVISION: 4.7, GCID: 12",
        ),
        (
            "usr/local/cuda/version.json",
            r#"{"other":{"version":"1.0.0"}, "cuda": {"name":"CUDA SDK","version":"12.6.4"}}"#,
        ),
        (
            "proc/meminfo",
            "MemTotal: 8000 kB\nMemFree: 1000 kB\nMemAvailable: 3000 kB\n",
        ),
        ("proc/uptime", "123.99 0.25\n"),
        ("sys/devices/platform/17000000.gpu/load", "127"),
        (
            "sys/devices/platform/17000000.gpu/devfreq/17000000.gpu/cur_freq",
            "306000000",
        ),
        (
            "sys/devices/platform/17000000.gpu/gr0_fecs_ecc_corrected_err_count",
            "0",
        ),
        (
            "sys/devices/platform/17000000.gpu/gr0_fecs_ecc_uncorrected_err_count",
            "2",
        ),
        ("sys/class/thermal/thermal_zone0/type", "cpu-thermal"),
        ("sys/class/thermal/thermal_zone0/temp", "85000"),
        ("sys/class/thermal/thermal_zone1/type", "gpu-thermal"),
        ("sys/class/thermal/thermal_zone1/temp", "43718"),
        ("sys/class/hwmon/hwmon2/name", "ina3221"),
        ("sys/class/hwmon/hwmon2/in1_label", "VDD_IN"),
        ("sys/class/hwmon/hwmon2/in1_input", "19000"),
        ("sys/class/hwmon/hwmon2/curr1_input", "1000"),
        ("sys/class/hwmon/hwmon2/in2_label", "VDD_CPU_GPU_CV"),
        ("sys/class/hwmon/hwmon2/in2_input", "5000"),
        ("sys/class/hwmon/hwmon2/curr2_input", "100"),
        ("sys/class/hwmon/hwmon0/name", "pwmfan"),
        ("sys/class/hwmon/hwmon0/pwm1", "76"),
        ("sys/class/hwmon/hwmon1/name", "pwm_tach"),
        ("sys/class/hwmon/hwmon1/rpm", "1513"),
        ("sys/kernel/debug/bpmp/debug/clk/emc/rate", "1200000000"),
    ] {
        board.write(file, data);
    }
    let mut collector = board.collector();
    let g = collector.sample().unwrap().pop().unwrap();
    assert_eq!(g.name, "NVIDIA Jetson Orin Nano");
    assert_eq!(g.driver.as_deref(), Some("L4T 36.4.7"));
    assert_eq!(g.compute_capability.as_deref(), Some("8.7"));
    assert_eq!(g.cuda.as_deref(), Some("12.6"));
    assert_eq!(
        (g.utilization, g.graphics_clock, g.memory_clock, g.uptime),
        (Some(12), Some(306), Some(1200), Some(123))
    );
    assert_eq!(
        (g.temperature, g.fan, g.fan_rpm, g.ecc_errors),
        (Some(43), Some(29), Some(1513), Some(2))
    );
    assert_eq!(
        (g.memory_used, g.memory_total, g.memory_free),
        (Some(5000 * 1024), Some(8000 * 1024), Some(3000 * 1024))
    );
    let info = g.jetson.unwrap();
    assert!(info.shared_ram && info.sysfs);
    assert_eq!(info.rail.as_deref(), Some("VDD_CPU_GPU_CV"));
    assert_eq!((g.power, g.power_limit), (Some(0.5), None));
    assert_eq!((g.sm_clock, g.pcie_rx, g.pcie_tx), (None, None, None));
    board.write("sys/devices/platform/17000000.gpu/load", "0");
    board.write("sys/class/hwmon/hwmon2/curr2_input", "0");
    let g = collector.sample().unwrap().pop().unwrap();
    assert_eq!((g.utilization, g.power), (Some(0), Some(0.0)));
    board.write("sys/devices/platform/17000000.gpu/load", "bad");
    board.write("sys/class/hwmon/hwmon2/curr2_input", "unknown");
    board.write("proc/meminfo", "MemTotal: 10 kB\nMemAvailable: 11 kB");
    let g = collector.sample().unwrap().pop().unwrap();
    assert_eq!((g.utilization, g.power, g.memory_used), (None, None, None));
    assert_eq!(g.graphics_clock, Some(306));
    assert_eq!(g.jetson.unwrap().rail.as_deref(), Some("VDD_CPU_GPU_CV"));
}

#[test]
fn xavier_supports_class_devfreq_and_legacy_ina3221_milliwatts() {
    let board = Board::new();
    for (path, value) in [
        ("proc/device-tree/model", "NVIDIA Jetson AGX Xavier\0"),
        ("sys/class/devfreq/17000000.gv11b/cur_freq", "675000000"),
        ("sys/devices/platform/17000000.gv11b/load", "1000"),
        (
            "sys/bus/i2c/drivers/ina3221x/1-0040/iio:device0/rail_name_0",
            "VDD_GPU",
        ),
        (
            "sys/bus/i2c/drivers/ina3221x/1-0040/iio:device0/in_power0_input",
            "1234",
        ),
    ] {
        board.write(path, value);
    }
    let g = board.collector().sample().unwrap().pop().unwrap();
    assert_eq!(g.compute_capability.as_deref(), Some("7.2"));
    assert_eq!(
        (g.graphics_clock, g.utilization, g.power),
        (Some(675), Some(100), Some(1.234))
    );
    assert_eq!(g.jetson.unwrap().rail.as_deref(), Some("VDD_GPU"));
    assert_eq!(
        (g.ecc_errors, g.fan, g.temperature, g.uptime),
        (None, None, None, None)
    );
}

#[test]
fn selects_nvml_by_board_and_preserves_unknown_identity() {
    let b = Board::new();
    b.write("proc/device-tree/model", "Raspberry Pi 5\0");
    assert_eq!(backend(&b.0), None);
    assert!(
        matches!(Collector::from_root(&b.0, 1), Err(e) if e.kind()==io::ErrorKind::Unsupported)
    );
    b.write("proc/device-tree/model", "NVIDIA Jetson Orin Nano\0");
    b.write("etc/nv_tegra_release", "# R39 (release), REVISION: 2.0");
    assert_eq!(backend(&b.0), Some(Backend::Sysfs));
    b.write(
        "proc/device-tree/model",
        "NVIDIA Jetson AGX Thor Developer Kit\0",
    );
    assert_eq!(backend(&b.0), Some(Backend::Nvml));
    b.write("proc/device-tree/model", "Custom Carrier\0");
    b.write(
        "proc/device-tree/compatible",
        "vendor,carrier\0nvidia,tegra264\0",
    );
    assert_eq!(backend(&b.0), Some(Backend::Nvml));
    b.write("proc/device-tree/compatible", "nvidia,tegra2640\0");
    assert_eq!(backend(&b.0), Some(Backend::Sysfs));
    let g = b.collector().sample().unwrap().pop().unwrap();
    assert!(g.compute_capability.is_none());
}
