#[cfg(any(target_os = "linux", all(test, unix)))]
pub mod jetson;
#[cfg(any(target_os = "linux", all(test, unix)))]
mod jetson_process;
pub mod mock;
#[cfg(any(target_os = "linux", target_os = "windows"))]
pub mod nvml;
pub mod ui;

use crossterm::event::KeyCode;
use std::{io, time::Duration};
use xtop_rpi::timeline::Timeline;

#[derive(Clone, Debug, Default)]
pub struct Process {
    pub pid: u32,
    pub kind: String,
    pub name: String,
    pub command: String,
    pub memory: Option<u64>,
}

#[derive(Clone, Debug, Default)]
pub struct JetsonInfo {
    pub rail: Option<String>,
    pub power_mode: Option<String>,
    pub shared_ram: bool,
    pub sysfs: bool,
}

#[derive(Clone, Debug, Default)]
pub struct Gpu {
    pub index: u32,
    pub name: String,
    pub uuid: Option<String>,
    pub driver: Option<String>,
    pub cuda: Option<String>,
    pub compute_capability: Option<String>,
    pub utilization: Option<u32>,
    // Device memory and per-process allocations are in bytes.
    pub memory_used: Option<u64>,
    pub memory_total: Option<u64>,
    pub memory_free: Option<u64>,
    pub power: Option<f64>,
    pub power_limit: Option<f64>,
    pub temperature: Option<u32>,
    pub fan: Option<u32>,
    pub fan_rpm: Option<u32>,
    pub p_state: Option<String>,
    pub graphics_clock: Option<u32>,
    pub sm_clock: Option<u32>,
    pub memory_clock: Option<u32>,
    // NVML reports PCIe throughput in KiB/s.
    pub pcie_rx: Option<u32>,
    pub pcie_tx: Option<u32>,
    pub pcie_gen: Option<String>,
    pub pcie_width: Option<String>,
    pub uptime: Option<u64>,
    pub ecc_errors: Option<u64>,
    pub performance_cap: Option<String>,
    pub processes: Option<Vec<Process>>,
    pub jetson: Option<JetsonInfo>,
}

#[derive(Clone, Copy)]
pub enum Metric {
    Utilization,
    Memory,
    Power,
    Temperature,
    PcieRx,
    PcieTx,
}

#[derive(Default, PartialEq, Eq, Debug)]
pub enum Page {
    #[default]
    Overview,
    Details,
    Processes,
}

// Only the six plotted values are retained per GPU per sample.
struct Reading {
    index: u32,
    uuid: Option<String>,
    metrics: [Option<f64>; 6],
}

impl From<&Gpu> for Reading {
    fn from(g: &Gpu) -> Self {
        Self {
            index: g.index,
            uuid: g.uuid.clone(),
            metrics: [
                g.utilization.map(f64::from),
                g.memory_used.map(|v| v as f64),
                g.power,
                g.temperature.map(f64::from),
                g.pcie_rx.map(f64::from),
                g.pcie_tx.map(f64::from),
            ],
        }
    }
}

#[derive(Default)]
pub struct State {
    pub gpus: Vec<Gpu>,
    pub selected: usize,
    pub page: Page,
    pub blocks: bool,
    pub scroll: usize,
    history: Timeline<Vec<Reading>>,
}

impl State {
    pub fn record(&mut self, at: Duration, gpus: Vec<Gpu>, missed: bool) -> io::Result<()> {
        if gpus.is_empty() {
            return Err(io::Error::other("no NVIDIA GPUs were found"));
        }
        if let Some(previous) = self.gpus.get(self.selected) {
            self.selected = gpus
                .iter()
                .position(|g| match &previous.uuid {
                    Some(uuid) => g.uuid.as_ref() == Some(uuid),
                    None => g.index == previous.index,
                })
                .unwrap_or(0);
        }
        self.history
            .record(at, gpus.iter().map(Reading::from).collect(), missed);
        self.gpus = gpus;
        self.scroll = self.scroll.min(self.last_process());
        Ok(())
    }

    pub fn series(&self, index: u32, metric: Metric) -> Vec<(f64, Option<f64>)> {
        let Some(device) = self.gpus.iter().find(|g| g.index == index) else {
            return Vec::new();
        };
        self.history.series(|cards| {
            cards
                .iter()
                .find(|sample| match &device.uuid {
                    Some(uuid) => sample.uuid.as_ref() == Some(uuid),
                    None => sample.uuid.is_none() && sample.index == index,
                })?
                .metrics[metric as usize]
        })
    }

    fn last_process(&self) -> usize {
        self.gpus
            .get(self.selected)
            .and_then(|g| g.processes.as_ref())
            .map_or(0, |p| p.len().saturating_sub(1))
    }

    pub fn keypress(&mut self, key: KeyCode) -> bool {
        let len = self.gpus.len();
        if len == 0 {
            return false;
        }
        let previous = self.selected;
        match key {
            KeyCode::Char('g') | KeyCode::Esc => self.page = Page::Overview,
            KeyCode::Char('d') => self.page = Page::Details,
            KeyCode::Char('p') => self.page = Page::Processes,
            KeyCode::Char('s') => self.blocks = !self.blocks,
            KeyCode::Home if self.page == Page::Processes => self.scroll = 0,
            KeyCode::End if self.page == Page::Processes => self.scroll = self.last_process(),
            KeyCode::Up | KeyCode::PageUp if self.page == Page::Processes => {
                self.scroll = self
                    .scroll
                    .saturating_sub(if key == KeyCode::Up { 1 } else { 8 })
            }
            KeyCode::Down | KeyCode::PageDown if self.page == Page::Processes => {
                self.scroll = (self.scroll + if key == KeyCode::Down { 1 } else { 8 })
                    .min(self.last_process())
            }
            KeyCode::Right | KeyCode::Down | KeyCode::Char('j') => {
                self.selected = (previous + 1) % len
            }
            KeyCode::Left | KeyCode::Up | KeyCode::Char('k') => {
                self.selected = (previous + len - 1) % len
            }
            KeyCode::Char(c @ '1'..='9') if (c as usize - '1' as usize) < len => {
                self.selected = c as usize - '1' as usize
            }
            _ => return false,
        }
        if self.selected != previous {
            self.scroll = 0;
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn board(index: u32, uuid: &str, value: Option<u32>) -> Gpu {
        Gpu {
            index,
            uuid: Some(uuid.into()),
            utilization: value,
            ..Default::default()
        }
    }

    #[test]
    fn history_follows_the_selected_device_and_preserves_missing_data() {
        let mut state = State::default();
        let a = board(0, "a", None);
        let b = board(1, "b", Some(80));
        state
            .record(Duration::ZERO, vec![a.clone(), b.clone()], false)
            .unwrap();
        state.keypress(KeyCode::Char('2'));
        let mut b_new = b;
        b_new.index = 0;
        b_new.utilization = Some(0);
        state
            .record(
                Duration::from_secs(2),
                vec![b_new, board(1, "a", None)],
                true,
            )
            .unwrap();
        assert_eq!(state.selected, 0);
        assert_eq!(
            state.series(0, Metric::Utilization),
            vec![(-2., Some(80.)), (-1., None), (0., Some(0.))]
        );
        assert!(state
            .series(1, Metric::Utilization)
            .iter()
            .all(|v| v.1.is_none()));
        state
            .record(Duration::from_secs(70), vec![a], false)
            .unwrap();
        assert_eq!(state.series(0, Metric::Utilization), vec![(0., None)]);
    }

    #[test]
    fn process_cursor_clamps_after_exit_and_resets_on_device_change() {
        let mut g = board(0, "a", Some(0));
        g.processes = Some(vec![Process::default(); 14]);
        let mut state = State::default();
        let b = board(1, "b", None);
        state
            .record(Duration::ZERO, vec![g.clone(), b.clone()], false)
            .unwrap();
        state.keypress(KeyCode::Char('p'));
        state.keypress(KeyCode::End);
        assert_eq!(state.scroll, 13);
        g.processes.as_mut().unwrap().truncate(3);
        state
            .record(Duration::from_secs(2), vec![g, b], false)
            .unwrap();
        assert_eq!(state.scroll, 2);
        state.keypress(KeyCode::Right);
        assert_eq!((state.selected, state.scroll), (1, 0));
    }
}
