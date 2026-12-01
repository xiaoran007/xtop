use super::Gpu;
use std::{
    fs,
    path::{Path, PathBuf},
};

fn entries(dir: &Path) -> impl Iterator<Item = PathBuf> {
    fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
}

fn text(path: &Path) -> Option<String> {
    Some(fs::read_to_string(path).ok()?.trim().to_owned())
}

fn value(path: &Path) -> Option<u64> {
    text(path)?.parse().ok()
}

fn mhz(path: &Path) -> Option<u32> {
    (value(path)? / 1_000_000).try_into().ok()
}

enum RailSensor {
    VoltageCurrent(PathBuf, PathBuf), // hwmon mV, mA
    Milliwatts(PathBuf),              // Tegra's older IIO driver
}

impl RailSensor {
    fn watts(&self) -> Option<f64> {
        match self {
            Self::VoltageCurrent(v, a) => Some(value(v)? as f64 * value(a)? as f64 / 1_000_000.),
            Self::Milliwatts(p) => Some(value(p)? as f64 / 1000.),
        }
    }
}

#[derive(Default)]
pub(super) struct Sensors {
    load: Option<PathBuf>,
    clock: Option<PathBuf>,
    emc: Option<PathBuf>,
    temperatures: Vec<PathBuf>,
    fan_pwm: Option<PathBuf>,
    fan_rpm: Option<PathBuf>,
    ecc: Vec<PathBuf>,
    rail: Option<(String, RailSensor)>,
}

impl Sensors {
    pub(super) fn discover(sys: &Path) -> Self {
        let mut sensors = Self::default();
        sensors.find_gpu(sys);
        sensors.emc = [
            "class/devfreq/bwmgr/cur_freq",
            "kernel/debug/bpmp/debug/clk/emc/rate",
        ]
        .map(|name| sys.join(name))
        .into_iter()
        .find(|p| p.is_file());
        for zone in entries(&sys.join("class/thermal")) {
            if text(&zone.join("type")).is_some_and(|s| {
                let s = s.to_ascii_lowercase();
                s.contains("gpu") || s.contains("gv11b")
            }) {
                sensors.temperatures.push(zone.join("temp"));
            }
        }
        let mut rails = Vec::new();
        for dir in entries(&sys.join("class/hwmon")) {
            let Some(name) = text(&dir.join("name")) else {
                continue;
            };
            match name.to_ascii_lowercase().as_str() {
                "ina3221" => {
                    for ch in 1..=3 {
                        if let Some(label) = text(&dir.join(format!("in{ch}_label"))) {
                            let v = dir.join(format!("in{ch}_input"));
                            let a = dir.join(format!("curr{ch}_input"));
                            if v.is_file() && a.is_file() {
                                rails.push((label, RailSensor::VoltageCurrent(v, a)));
                            }
                        }
                    }
                }
                "pwmfan" | "pwm-fan" => {
                    sensors.fan_pwm = Some(dir.join("pwm1"));
                    if dir.join("fan1_input").is_file() {
                        sensors.fan_rpm = Some(dir.join("fan1_input"));
                    }
                }
                name if name.contains("tach") => {
                    sensors.fan_rpm = ["rpm", "fan1_input"]
                        .map(|s| dir.join(s))
                        .into_iter()
                        .find(|p| p.is_file())
                        .or(sensors.fan_rpm);
                }
                _ => (),
            }
        }
        // L4T R32 exposes INA3221 channels under its IIO driver instead of hwmon.
        for bus in entries(&sys.join("bus/i2c/drivers/ina3221x")) {
            for dir in entries(&bus).filter(|p| {
                p.file_name()
                    .is_some_and(|n| n.to_string_lossy().starts_with("iio:device"))
            }) {
                for ch in 0..3 {
                    if let Some(label) = text(&dir.join(format!("rail_name_{ch}"))) {
                        let power = dir.join(format!("in_power{ch}_input"));
                        if power.is_file() {
                            rails.push((label, RailSensor::Milliwatts(power)));
                        }
                    }
                }
            }
        }
        // Choose the most specific measured rail and keep that rail for the
        // full history. A failed sample produces a gap rather than a scope change.
        let preference = [
            "VDD_GPU",
            "GPU",
            "VDD_SYS_GPU",
            "POM_5V_GPU",
            "VDD_GPU_SOC",
            "VDD_CPU_GPU_CV",
            "VDD_CPU_GPU",
            "VDD_IN",
            "POM_5V_IN",
        ];
        sensors.rail = rails
            .into_iter()
            .filter_map(|(label, sensor)| {
                let rank = preference.iter().position(|known| *known == label)?;
                Some((rank, label, sensor))
            })
            .min_by_key(|(rank, _, _)| *rank)
            .map(|(_, label, sensor)| (label, sensor));
        sensors
    }

    fn find_gpu(&mut self, sys: &Path) {
        // GPU platform and devfreq names differ between Tegra generations and
        // kernel releases. A class device points back to its platform via "device".
        let names = [
            "17000000.gpu",
            "17000000.ga10b",
            "17000000.gv11b",
            "17000000.gp10b",
            "57000000.gpu",
            "57000000.gm20b",
            "gpu.0",
        ];
        for name in names {
            let class = sys.join("class/devfreq").join(name);
            for base in [
                class.join("device"),
                sys.join("devices/platform").join(name),
                sys.join("devices/platform/bus@0").join(name),
                sys.join("devices").join(name),
            ] {
                if !base.is_dir() {
                    continue;
                }
                if self.load.is_none() && base.join("load").is_file() {
                    self.load = Some(base.join("load"));
                }
                if self.clock.is_none() {
                    self.clock = entries(&base.join("devfreq"))
                        .map(|dir| dir.join("cur_freq"))
                        .chain([base.join("devfreq_dev/cur_freq")])
                        .find(|p| p.is_file());
                }
                // The same physical attributes may be reachable via several
                // aliases. Use the first complete set of ECC files only once.
                if self.ecc.is_empty() {
                    self.ecc = entries(&base)
                        .filter(|p| {
                            p.file_name().is_some_and(|n| {
                                let name = n.to_string_lossy();
                                name.contains("ecc") && name.ends_with("count")
                            })
                        })
                        .collect();
                }
            }
            if self.clock.is_none() && class.join("cur_freq").is_file() {
                self.clock = Some(class.join("cur_freq"));
            }
        }
    }

    pub(super) fn rail_name(&self) -> Option<&str> {
        self.rail.as_ref().map(|(name, _)| name.as_str())
    }

    pub(super) fn sample(&self, g: &mut Gpu) {
        g.utilization = self
            .load
            .as_deref()
            .and_then(value)
            .filter(|v| *v <= 1000)
            .map(|v| (v / 10) as u32);
        g.graphics_clock = self.clock.as_deref().and_then(mhz);
        g.memory_clock = self.emc.as_deref().and_then(mhz);
        g.temperature = self
            .temperatures
            .iter()
            .filter_map(|p| value(p))
            .max()
            .and_then(|v| (v / 1000).try_into().ok());
        g.fan = self
            .fan_pwm
            .as_deref()
            .and_then(value)
            .filter(|v| *v <= 255)
            .map(|v| (100 * v / 255) as u32);
        g.fan_rpm = self
            .fan_rpm
            .as_deref()
            .and_then(value)
            .and_then(|v| v.try_into().ok());
        g.power = self.rail.as_ref().and_then(|(_, src)| src.watts());
        if !self.ecc.is_empty() {
            g.ecc_errors = self
                .ecc
                .iter()
                .try_fold(0_u64, |sum, p| sum.checked_add(value(p)?));
        }
    }
}
