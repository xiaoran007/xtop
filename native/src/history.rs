use std::time::Duration;
use xtop_rpi::timeline::Timeline;

use crate::collector::Snapshot;

pub use xtop_rpi::WINDOW;

#[derive(Clone, Copy)]
pub enum Metric<'a> {
    Cpu,
    Memory,
    Temperature,
    Core(&'a str),
}

impl Metric<'_> {
    fn value(self, sample: &Snapshot) -> Option<f64> {
        match self {
            Self::Cpu => sample.cpu,
            Self::Memory => sample.memory.map(|(used_kib, _)| used_kib as f64),
            Self::Temperature => sample.temperature,
            Self::Core(name) => sample.cores.iter().find(|(id, _)| id == name)?.1,
        }
    }
}

#[derive(Default)]
pub struct History(Timeline<Snapshot>);

impl History {
    pub fn record(&mut self, at: Duration, sample: Snapshot, missed: bool) {
        self.0.record(at, sample, missed);
    }

    pub fn latest(&self) -> &Snapshot {
        self.0.latest()
    }

    pub fn memory_capacity(&self) -> Option<u64> {
        self.0
            .entries
            .iter()
            .rev()
            .find_map(|entry| entry.sample.memory.map(|(_, total)| total))
    }

    pub fn series(&self, metric: Metric<'_>) -> Vec<(f64, Option<f64>)> {
        self.0.series(|snapshot| metric.value(snapshot))
    }

    pub fn core_summary(&self, name: &str) -> (Option<f64>, Option<f64>) {
        let Some(last) = self.0.entries.back() else {
            return (None, None);
        };
        let start = last.at.saturating_sub(WINDOW);
        let metric = Metric::Core(name);
        let mut weighted_sum = 0.0;
        let mut seconds = 0.0;
        let mut peak: Option<f64> = None;
        let mut count = 0;
        for entry in &self.0.entries {
            if let Some(value) = metric.value(&entry.sample) {
                let weight = entry
                    .interval
                    .unwrap_or_default()
                    .min(entry.at - start)
                    .as_secs_f64();
                weighted_sum += value * weight;
                seconds += weight;
                peak = Some(peak.map_or(value, |previous| previous.max(value)));
                count += 1;
            }
        }
        let average = if seconds > 0.0 {
            Some(weighted_sum / seconds)
        } else if count == 1 {
            peak
        } else {
            None
        };
        (average, peak)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(cpu: Option<f64>, cores: &[(&str, Option<f64>)]) -> Snapshot {
        Snapshot {
            model: "Pi".into(),
            cpu,
            cores: cores
                .iter()
                .map(|(id, usage)| (id.to_string(), *usage))
                .collect(),
            memory: Some((2_048, 8_192)),
            load: None,
            temperature: None,
        }
    }

    #[test]
    fn switching_rate_preserves_elapsed_time_and_weights_cpu_intervals() {
        let mut history = History::default();
        assert!(history.series(Metric::Cpu).is_empty());
        for (ms, cpu) in [(0, None), (500, Some(100.0)), (2_500, Some(0.0))] {
            history.record(
                Duration::from_millis(ms),
                sample(cpu, &[("cpu0", cpu)]),
                false,
            );
        }
        assert_eq!(
            history.series(Metric::Cpu),
            [(-2.5, None), (-2.0, Some(100.0)), (0.0, Some(0.0))]
        );
        assert_eq!(history.core_summary("cpu0"), (Some(20.0), Some(100.0)));
        assert_eq!(history.series(Metric::Memory)[2], (0.0, Some(2_048.0)));
        assert!(history
            .series(Metric::Temperature)
            .iter()
            .all(|(_, value)| value.is_none()));
        assert_eq!(history.latest().cpu, Some(0.0));
    }

    #[test]
    fn stale_samples_expire_and_partial_intervals_are_clipped_to_window() {
        let mut history = History::default();
        for (s, v) in [(0, 99.0), (10, 60.0), (65, 0.0)] {
            history.record(
                Duration::from_secs(s),
                sample(Some(v), &[("cpu0", Some(v))]),
                false,
            );
        }
        assert_eq!(
            history.series(Metric::Cpu),
            [(-55.0, Some(60.0)), (0.0, Some(0.0))]
        );
        // Only the last five seconds of the ten-second interval are visible.
        assert_eq!(history.core_summary("cpu0"), (Some(5.0), Some(60.0)));
    }

    #[test]
    fn gaps_and_core_identity_survive_reordering_and_disappearance() {
        let mut history = History::default();
        for (s, cores, missed) in [
            (1, vec![("cpu1", Some(80.0)), ("cpu2", Some(10.0))], false),
            (4, vec![("cpu2", Some(0.0)), ("cpu1", Some(20.0))], true),
            (6, vec![("cpu1", Some(40.0))], false),
        ] {
            history.record(Duration::from_secs(s), sample(None, &cores), missed);
        }
        assert_eq!(
            history.series(Metric::Core("cpu2")),
            [
                (-5.0, Some(10.0)),
                (-3.5, None),
                (-2.0, Some(0.0)),
                (0.0, None)
            ]
        );
        assert_eq!(history.core_summary("cpu1"), (Some(40.0), Some(80.0)));
        assert_eq!(history.core_summary("cpu9"), (None, None));
        history.record(
            Duration::from_secs(100),
            sample(None, &[("cpu2", Some(7.0))]),
            true,
        );
        assert_eq!(history.series(Metric::Core("cpu2")), [(0.0, Some(7.0))]);
        assert_eq!(history.core_summary("cpu2"), (Some(7.0), Some(7.0)));
    }
}
