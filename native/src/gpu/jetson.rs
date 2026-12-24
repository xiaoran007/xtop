//! Jetson integrated GPU telemetry exposed by the Tegra kernel drivers.
mod identity;
mod sensors;

use super::{jetson_process, Gpu, JetsonInfo};
use std::{
    fs, io,
    path::{Path, PathBuf},
};

pub(crate) use identity::{backend, Backend};
#[cfg(target_os = "linux")]
pub(crate) use identity::{l4t_version, power_mode};

pub struct Collector {
    identity: Gpu,
    proc_root: PathBuf,
    uid: u32,
    sensors: sensors::Sensors,
}

impl Collector {
    #[cfg(target_os = "linux")]
    pub fn new() -> io::Result<Self> {
        Self::from_root(Path::new("/"), jetson_process::current_uid()?)
    }

    fn from_root(root: &Path, uid: u32) -> io::Result<Self> {
        let mut identity = identity::board(root)?;
        let sensors = sensors::Sensors::discover(&root.join("sys"));
        let info = JetsonInfo {
            rail: sensors.rail_name().map(str::to_owned),
            power_mode: None,
            shared_ram: true,
            sysfs: true,
        };
        identity.jetson = Some(info);
        if root == Path::new("/") {
            identity::read_tools(&mut identity);
        }
        Ok(Self {
            identity,
            proc_root: root.join("proc"),
            uid,
            sensors,
        })
    }

    pub fn sample(&mut self) -> io::Result<Vec<Gpu>> {
        let mut gpu = self.identity.clone();
        self.sensors.sample(&mut gpu);
        if let Some((used, total, available)) = fs::read_to_string(self.proc_root.join("meminfo"))
            .ok()
            .and_then(|text| xtop_rpi::linux::memory_bytes(&text))
        {
            gpu.memory_used = Some(used);
            gpu.memory_total = Some(total);
            gpu.memory_free = Some(available);
        }
        gpu.uptime = fs::read_to_string(self.proc_root.join("uptime"))
            .ok()
            .and_then(|text| {
                text.split_whitespace()
                    .next()?
                    .split('.')
                    .next()?
                    .parse()
                    .ok()
            });
        gpu.processes = jetson_process::list(&self.proc_root, self.uid);
        Ok(vec![gpu])
    }
}

#[cfg(test)]
mod tests;
