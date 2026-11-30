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
            if let Some((used, total, free)) = memory(&self.nvml, &device) {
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
