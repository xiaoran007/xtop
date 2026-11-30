use std::collections::HashMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

#[derive(Debug)]
pub struct Snapshot {
    pub model: String,
    pub cpu: Option<f64>,
    pub cores: Vec<(String, Option<f64>)>,
    /// Used and total physical memory in KiB. Used excludes MemAvailable.
    pub memory: Option<(u64, u64)>,
    pub load: Option<[f64; 3]>,
    pub temperature: Option<f64>,
}

// /proc/stat includes guest and guest_nice in user and nice already.
type Ticks = [u64; 8];

pub struct Collector {
    model: String,
    proc_dir: PathBuf,
    temperature_path: Option<PathBuf>,
    previous: HashMap<String, Option<Ticks>>,
}

impl Collector {
    pub fn new() -> io::Result<Self> {
        Self::from_paths(Path::new("/proc"), Path::new("/sys/class/thermal"))
    }

    fn from_paths(proc_dir: &Path, thermal_dir: &Path) -> io::Result<Self> {
        let unsupported = || {
            io::Error::new(
                io::ErrorKind::Unsupported,
                "Raspberry Pi board not detected",
            )
        };
        let model = fs::read_to_string(proc_dir.join("device-tree/model")).map_err(|error| {
            if error.kind() == io::ErrorKind::NotFound {
                unsupported()
            } else {
                error
            }
        })?;
        let model = model.trim_end_matches(|c: char| c == '\0' || c.is_whitespace());
        if !model.starts_with("Raspberry Pi ") {
            return Err(unsupported());
        }
        Ok(Self {
            model: model.to_owned(),
            proc_dir: proc_dir.to_owned(),
            temperature_path: cpu_temperature_path(thermal_dir),
            previous: HashMap::new(),
        })
    }

    pub fn sample(&mut self) -> io::Result<Snapshot> {
        let counters = fs::read_to_string(self.proc_dir.join("stat"))?;
        let mut current = HashMap::new();
        let mut cpu = None;
        let mut cores = Vec::new();
        for line in counters.lines() {
            let mut fields = line.split_ascii_whitespace();
            let Some(name) = fields.next() else { continue };
            let Some(suffix) = name.strip_prefix("cpu") else {
                continue;
            };
            if !suffix.bytes().all(|byte| byte.is_ascii_digit()) {
                continue;
            }
            let ticks = parse_ticks(fields);
            let percent = match (self.previous.get(name), ticks) {
                (Some(Some(previous)), Some(now)) => busy_percent(previous, &now),
                _ => None,
            };
            current.insert(name.to_owned(), ticks);
            if suffix.is_empty() {
                cpu = percent;
            } else {
                cores.push((name.to_owned(), percent));
            }
        }
        if !current.contains_key("cpu") {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "missing aggregate CPU row in /proc/stat",
            ));
        }
        // A changed set of online CPUs isn't a comparable whole-board interval.
        if current.len() != self.previous.len()
            || current.keys().any(|cpu| !self.previous.contains_key(cpu))
        {
            cpu = None;
        }
        self.previous = current;
        let memory = fs::read_to_string(self.proc_dir.join("meminfo"))
            .ok()
            .and_then(|v| parse_memory(&v));
        let load = fs::read_to_string(self.proc_dir.join("loadavg"))
            .ok()
            .and_then(|v| parse_load(&v));
        let temperature = self
            .temperature_path
            .as_ref()
            .and_then(|path| fs::read_to_string(path).ok())
            .and_then(|v| v.trim().parse::<i32>().ok())
            .map(|millidegrees| f64::from(millidegrees) / 1000.0);
        Ok(Snapshot {
            model: self.model.clone(),
            cpu,
            cores,
            memory,
            load,
            temperature,
        })
    }
}

fn parse_ticks<'a>(fields: impl Iterator<Item = &'a str>) -> Option<Ticks> {
    let mut ticks = [0; 8];
    let mut count = 0;
    for (slot, value) in ticks.iter_mut().zip(fields) {
        *slot = value.parse().ok()?;
        count += 1;
    }
    (count >= 4).then_some(ticks)
}

fn busy_percent(before: &Ticks, after: &Ticks) -> Option<f64> {
    let mut total = 0_u64;
    let mut busy = 0_u64;
    for (index, (&before, &after)) in before.iter().zip(after).enumerate() {
        let delta = after.checked_sub(before)?;
        total = total.checked_add(delta)?;
        // idle and iowait are the fourth and fifth fields.
        if index != 3 && index != 4 {
            busy = busy.checked_add(delta)?;
        }
    }
    (total > 0).then(|| 100.0 * busy as f64 / total as f64)
}

fn parse_memory(text: &str) -> Option<(u64, u64)> {
    let kib = |key: &str| -> Option<u64> {
        let mut fields = text
            .lines()
            .find_map(|line| line.strip_prefix(key))?
            .split_ascii_whitespace();
        let value = fields.next()?.parse().ok()?;
        (fields.next() == Some("kB")).then_some(value)
    };
    let total = kib("MemTotal:")?;
    (total > 0).then_some((total.checked_sub(kib("MemAvailable:")?)?, total))
}

fn parse_load(text: &str) -> Option<[f64; 3]> {
    let mut fields = text.split_ascii_whitespace();
    let mut loads = [0.0_f64; 3];
    for load in &mut loads {
        *load = fields.next()?.parse().ok()?;
        if !load.is_finite() || *load < 0.0 {
            return None;
        }
    }
    Some(loads)
}

fn cpu_temperature_path(thermal_dir: &Path) -> Option<PathBuf> {
    for entry in fs::read_dir(thermal_dir).ok()?.flatten() {
        if !entry
            .file_name()
            .to_string_lossy()
            .starts_with("thermal_zone")
        {
            continue;
        }
        let zone = entry.path();
        if fs::read_to_string(zone.join("type")).is_ok_and(|kind| kind.trim() == "cpu-thermal") {
            return Some(zone.join("temp"));
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::{SystemTime, UNIX_EPOCH};

    struct Fixtures(PathBuf);

    impl Fixtures {
        fn new() -> Self {
            static NEXT_ID: AtomicUsize = AtomicUsize::new(0);
            let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
            let nonce = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos();
            let path =
                std::env::temp_dir().join(format!("xtop-pi-{}-{nonce}-{id}", std::process::id()));
            fs::create_dir(&path).unwrap();
            Self(path)
        }

        fn write(&self, name: &str, contents: &str) {
            let path = self.0.join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, contents).unwrap();
        }
    }

    impl Drop for Fixtures {
        fn drop(&mut self) {
            fs::remove_dir_all(&self.0).unwrap();
        }
    }

    #[test]
    fn samples_whole_board_and_core_deltas_from_a_pi_device_tree() {
        let files = Fixtures::new();
        files.write("device-tree/model", "Raspberry Pi 5 Model B Rev 1.0\0");
        files.write("thermal_zone0/type", "other-thermal\n");
        files.write("thermal_zone0/temp", "99000\n");
        files.write("thermal_zone2/type", "cpu-thermal\n");
        files.write("thermal_zone2/temp", "43250\n");
        files.write(
            "meminfo",
            "MemTotal: 8000 kB\nMemFree: 100 kB\nMemAvailable: 3000 kB\n",
        );
        files.write("loadavg", "1.25 2.50 3.75 1/150 756");
        files.write(
            "stat",
            "cpu 20 0 0 100 10 0 0 0 0 0\ncpu0 20 0 0 100 10 0 0 0 0 0\nintr 100\n",
        );
        let mut collector = Collector::from_paths(&files.0, &files.0).unwrap();
        let first = collector.sample().unwrap();
        assert_eq!(first.model, "Raspberry Pi 5 Model B Rev 1.0");
        assert_eq!(first.cpu, None);
        assert_eq!(first.cores, [("cpu0".into(), None)]);
        assert_eq!(first.memory, Some((5000, 8000)));
        assert_eq!(first.load, Some([1.25, 2.5, 3.75]));
        assert_eq!(first.temperature, Some(43.25));

        files.write(
            "stat",
            "cpu 30 0 0 110 30 0 0 0 10 0\ncpu0 30 0 0 110 30 0 0 0 10 0",
        );
        let next = collector.sample().unwrap();
        assert_eq!(next.cpu, Some(25.0));
        assert_eq!(next.cores, [("cpu0".into(), Some(25.0))]);
        assert_eq!(collector.sample().unwrap().cpu, None);

        files.write("stat", "cpu 40 0 0 130\ncpu0 40 0 0 120 30\ncpu1 1 0 0 10");
        let hotplug = collector.sample().unwrap();
        assert_eq!(hotplug.cpu, None);
        assert_eq!(
            hotplug.cores,
            [("cpu0".into(), Some(50.0)), ("cpu1".into(), None)]
        );
    }

    #[test]
    fn resets_bad_counters_and_reports_unavailable_optional_readings() {
        let files = Fixtures::new();
        files.write("device-tree/model", "Raspberry Pi Zero W Rev 1.1\0");
        files.write("stat", "cpu 100 0 0 100\ncpu0 100 0 0 100");
        let mut collector = Collector::from_paths(&files.0, &files.0).unwrap();
        let first = collector.sample().unwrap();
        assert_eq!(
            (first.memory, first.load, first.temperature),
            (None, None, None)
        );
        files.write("stat", "cpu 0 0 0 200\ncpu0 - 0 0 0");
        let bad = collector.sample().unwrap();
        assert_eq!(bad.cpu, None);
        assert_eq!(bad.cores[0].1, None);
        files.write("stat", "cpu 5 0 0 205\ncpu0 5 0 0 205");
        let recovered = collector.sample().unwrap();
        assert_eq!(recovered.cpu, Some(50.0));
        assert_eq!(recovered.cores[0].1, None);
        assert_eq!(parse_memory("MemTotal: 10 kB\nMemAvailable: 11 kB"), None);
        assert_eq!(parse_load("0.1 NaN 3.0"), None);
    }

    #[test]
    fn rejects_a_different_linux_board() {
        let files = Fixtures::new();
        files.write("device-tree/model", "NVIDIA Jetson Orin\0");
        assert!(
            matches!(Collector::from_paths(&files.0, &files.0), Err(e) if e.kind() == io::ErrorKind::Unsupported)
        );
    }
}
