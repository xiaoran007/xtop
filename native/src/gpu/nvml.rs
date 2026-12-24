use std::io;

use nvml_wrapper::{
    bitmasks::device::ThrottleReasons,
    cuda_driver_version_major, cuda_driver_version_minor,
    device::Device,
    enum_wrappers::device::{
        Clock, EccCounter, MemoryError, PcieUtilCounter, PerformanceState, TemperatureSensor,
    },
    error::{nvml_try, Bits, NvmlError},
    Nvml,
};
use sysinfo::{System, Uid};

use super::Gpu;
#[path = "process.rs"]
mod process;

pub struct Collector {
    nvml: Nvml,
    devices: Vec<Gpu>,
    owner: Option<Uid>,
}

impl Collector {
    pub fn new() -> io::Result<Self> {
        let nvml = open_nvml().map_err(io::Error::other)?;
        let count = nvml.device_count().map_err(io::Error::other)?;
        let driver = nvml.sys_driver_version().ok();
        let cuda = nvml.sys_cuda_driver_version().ok().map(|version| {
            format!(
                "{}.{}",
                cuda_driver_version_major(version),
                cuda_driver_version_minor(version)
            )
        });
        let mut devices = Vec::new();
        let mut inaccessible = None;
        for index in 0..count {
            let device = match nvml.device_by_index(index) {
                Ok(device) => device,
                Err(e @ (NvmlError::NoPermission | NvmlError::GpuLost)) => {
                    inaccessible = Some(e);
                    continue;
                }
                Err(e) => return Err(io::Error::other(e)),
            };
            devices.push(Gpu {
                index,
                name: device.name().map_err(io::Error::other)?,
                uuid: device.uuid().ok(),
                driver: driver.clone(),
                cuda: cuda.clone(),
                compute_capability: device
                    .cuda_compute_capability()
                    .ok()
                    .map(|cc| format!("{}.{}", cc.major, cc.minor)),
                ..Gpu::default()
            });
        }
        if devices.is_empty() {
            if let Some(e) = inaccessible {
                return Err(io::Error::other(e));
            }
        }
        Ok(Self {
            nvml,
            devices,
            owner: process::current_uid(),
        })
    }

    pub fn sample(&mut self) -> io::Result<Vec<Gpu>> {
        let mut gpus = self.devices.clone();
        let uptime = System::uptime();
        let mut lists = Vec::with_capacity(gpus.len());
        let system_memory = if gpus
            .iter()
            .any(|g| g.jetson.as_ref().is_some_and(|j| j.shared_ram))
        {
            std::fs::read_to_string("/proc/meminfo")
                .ok()
                .and_then(|text| xtop_rpi::linux::memory_bytes(&text))
        } else {
            None
        };
        for gpu in &mut gpus {
            let device = self
                .nvml
                .device_by_index(gpu.index)
                .map_err(io::Error::other)?;
            gpu.utilization = match device.utilization_rates() {
                Ok(u) => Some(u.gpu),
                Err(
                    e
                    @ (NvmlError::GpuLost | NvmlError::Uninitialized | NvmlError::DriverNotLoaded),
                ) => {
                    return Err(io::Error::other(e));
                }
                Err(_) => None,
            };
            let sizes = if gpu.jetson.as_ref().is_some_and(|j| j.shared_ram) {
                system_memory
            } else {
                memory(&self.nvml, &device)
            };
            if let Some((used, total, free)) = sizes {
                gpu.memory_used = available_bytes(used);
                gpu.memory_total = available_bytes(total);
                gpu.memory_free = available_bytes(free);
            }
            gpu.power = device.power_usage().ok().map(|v| f64::from(v) / 1000.0);
            gpu.power_limit = device
                .power_management_limit()
                .ok()
                .map(|v| f64::from(v) / 1000.0);
            gpu.temperature = device.temperature(TemperatureSensor::Gpu).ok();
            gpu.fan = device.fan_speed(0).ok();
            gpu.fan_rpm = device.fan_speed_rpm(0).ok();
            gpu.p_state = device
                .performance_state()
                .ok()
                .filter(|s| *s != PerformanceState::Unknown)
                .map(|s| format!("P{}", s.as_c()));
            gpu.graphics_clock = device.clock_info(Clock::Graphics).ok();
            gpu.sm_clock = device.clock_info(Clock::SM).ok();
            gpu.memory_clock = device.clock_info(Clock::Memory).ok();
            gpu.pcie_rx = device.pcie_throughput(PcieUtilCounter::Receive).ok();
            gpu.pcie_tx = device.pcie_throughput(PcieUtilCounter::Send).ok();
            gpu.pcie_gen = link(
                "Gen",
                device.current_pcie_link_gen().ok(),
                device.max_pcie_link_gen().ok(),
            );
            gpu.pcie_width = link(
                "x",
                device.current_pcie_link_width().ok(),
                device.max_pcie_link_width().ok(),
            );
            gpu.uptime = Some(uptime);
            gpu.ecc_errors = ecc_errors(&device);
            gpu.performance_cap = match device.current_throttle_reasons_strict() {
                Ok(v) => Some(throttle_labels(v)),
                Err(NvmlError::IncorrectBits(Bits::U64(bits))) => {
                    Some(throttle_labels(ThrottleReasons::from_bits_retain(bits)))
                }
                Err(_) => None,
            };
            lists.push(process::entries(&device));
        }
        for (gpu, processes) in gpus
            .iter_mut()
            .zip(process::resolve(lists, self.owner.as_ref()))
        {
            gpu.processes = processes;
        }
        Ok(gpus)
    }

    #[cfg(target_os = "linux")]
    pub fn identify_jetson(&mut self, l4t: Option<&str>, mode: Option<&str>) -> io::Result<()> {
        for gpu in &mut self.devices {
            // NVML can also enumerate a PCIe GPU attached to the carrier.
            if !is_thor_gpu(&gpu.name) {
                continue;
            }
            let device = self
                .nvml
                .device_by_index(gpu.index)
                .map_err(io::Error::other)?;
            // Pick a memory source once so a transient unavailable reading cannot
            // mix system-wide and driver-accounted usage in the same 60-second chart.
            let has_capacity = memory(&self.nvml, &device)
                .and_then(|(_, total, _)| available_bytes(total))
                .is_some_and(|total| total > 0);
            gpu.jetson = Some(super::JetsonInfo {
                rail: None,
                power_mode: mode.map(str::to_owned),
                shared_ram: !has_capacity,
                sysfs: false,
            });
            if let Some(l4t) = l4t {
                gpu.driver = Some(match gpu.driver.as_deref() {
                    Some(driver) => format!("{driver} / {l4t}"),
                    None => l4t.to_owned(),
                });
            }
        }
        Ok(())
    }
}

#[cfg(target_os = "linux")]
fn is_thor_gpu(name: &str) -> bool {
    name.split(|c: char| !c.is_ascii_alphanumeric())
        .any(|word| word.eq_ignore_ascii_case("thor") || word.eq_ignore_ascii_case("tegra264"))
}

#[cfg(not(windows))]
fn open_nvml() -> Result<Nvml, NvmlError> {
    Nvml::init()
}

#[cfg(windows)]
fn open_nvml() -> Result<Nvml, NvmlError> {
    use std::{env, path::PathBuf};
    // DCH drivers install in System32; standard NVIDIA drivers install in NVSMI.
    let dirs = [
        ("WINDIR", r"C:\Windows", r"System32\nvml.dll"),
        (
            "ProgramFiles",
            r"C:\Program Files",
            r"NVIDIA Corporation\NVSMI\nvml.dll",
        ),
    ];
    for (var, default, file) in dirs {
        let path = PathBuf::from(env::var_os(var).unwrap_or_else(|| default.into())).join(file);
        if path.is_file() {
            return Nvml::builder().lib_path(path.as_os_str()).init();
        }
    }
    Err(NvmlError::LibraryNotFound)
}

fn available_bytes(value: u64) -> Option<u64> {
    (value != u64::MAX).then_some(value)
}

fn memory(nvml: &Nvml, device: &Device<'_>) -> Option<(u64, u64, u64)> {
    match device.memory_info() {
        Ok(info) => Some((info.used, info.total, info.free)),
        // Pre-v2 drivers expose the original memory-info ABI used by pynvml.
        Err(NvmlError::FailedToLoadSymbol(_) | NvmlError::NotSupported) => {
            let get = nvml.lib().nvmlDeviceGetMemoryInfo.as_ref().ok()?;
            let mut info = std::mem::MaybeUninit::uninit();
            // SAFETY: the live device belongs to this library. NVML initializes
            // the entire v1 record before returning success.
            let info = unsafe {
                nvml_try(get(device.handle(), info.as_mut_ptr())).ok()?;
                info.assume_init()
            };
            Some((info.used, info.total, info.free))
        }
        Err(_) => None,
    }
}

fn link(prefix: &str, current: Option<u32>, maximum: Option<u32>) -> Option<String> {
    let current = current?;
    Some(match maximum {
        Some(max) if max > 0 && max != current => format!("{prefix}{current}/max{max}"),
        _ => format!("{prefix}{current}"),
    })
}

fn ecc_errors(device: &Device<'_>) -> Option<u64> {
    for counter in [EccCounter::Aggregate, EccCounter::Volatile] {
        let corrected = device
            .total_ecc_errors(MemoryError::Corrected, counter)
            .ok();
        let uncorrected = device
            .total_ecc_errors(MemoryError::Uncorrected, counter)
            .ok();
        if corrected.is_some() || uncorrected.is_some() {
            return Some(
                corrected
                    .unwrap_or_default()
                    .saturating_add(uncorrected.unwrap_or_default()),
            );
        }
    }
    None
}

fn throttle_labels(bits: ThrottleReasons) -> String {
    if bits.is_empty() {
        return "None".into();
    }
    let labels = [
        (ThrottleReasons::GPU_IDLE, "Idle"),
        (ThrottleReasons::APPLICATIONS_CLOCKS_SETTING, "App Clocks"),
        (ThrottleReasons::SW_POWER_CAP, "SW Power"),
        (ThrottleReasons::HW_SLOWDOWN, "HW Slowdown"),
        (ThrottleReasons::SYNC_BOOST, "Sync Boost"),
        (ThrottleReasons::SW_THERMAL_SLOWDOWN, "SW Thermal"),
        (ThrottleReasons::HW_THERMAL_SLOWDOWN, "HW Thermal"),
        (ThrottleReasons::HW_POWER_BRAKE_SLOWDOWN, "HW Power Brake"),
        (ThrottleReasons::DISPLAY_CLOCK_SETTING, "Display Clock"),
    ];
    let mut names: Vec<_> = labels
        .iter()
        .filter_map(|(flag, label)| bits.contains(*flag).then_some(*label))
        .collect();
    let unknown = bits.bits() & !ThrottleReasons::all().bits();
    let hex;
    if unknown != 0 {
        hex = format!("{unknown:#x}");
        names.push(&hex);
    }
    names.join(", ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(target_os = "linux")]
    #[test]
    fn host_ram_and_board_power_mode_belong_only_to_the_integrated_gpu() {
        assert!(is_thor_gpu("NVIDIA Thor"));
        assert!(is_thor_gpu("NVIDIA Jetson AGX Thor"));
        assert!(!is_thor_gpu("NVIDIA RTX A6000"));
    }

    #[test]
    fn formats_optional_driver_fields_without_losing_zero_or_unknown_bits() {
        assert_eq!(available_bytes(u64::MAX), None);
        assert_eq!(available_bytes(0), Some(0));
        assert_eq!(link("Gen", None, Some(4)), None);
        assert_eq!(link("x", Some(4), Some(16)).as_deref(), Some("x4/max16"));
        assert_eq!(throttle_labels(ThrottleReasons::empty()), "None");
        let flags = ThrottleReasons::GPU_IDLE
            | ThrottleReasons::SW_POWER_CAP
            | ThrottleReasons::from_bits_retain(1 << 40);
        assert_eq!(throttle_labels(flags), "Idle, SW Power, 0x10000000000");
    }
}
