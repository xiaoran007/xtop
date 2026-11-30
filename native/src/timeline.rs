use crate::WINDOW;
use std::{collections::VecDeque, time::Duration};

pub struct Entry<T> {
    pub at: Duration,
    // CPU percentages describe the interval ending at this observation.
    // The first observation and the first one after a missed poll have no weight.
    pub interval: Option<Duration>,
    pub sample: T,
}

pub struct Timeline<T> {
    pub entries: VecDeque<Entry<T>>,
}

impl<T> Default for Timeline<T> {
    fn default() -> Self {
        Self {
            entries: VecDeque::new(),
        }
    }
}

impl<T> Timeline<T> {
    pub fn record(&mut self, at: Duration, sample: T, missed: bool) {
        let interval = self
            .entries
            .back()
            .filter(|_| !missed)
            .map(|last| at - last.at);
        let start = at.saturating_sub(WINDOW);
        while self.entries.front().is_some_and(|entry| entry.at < start) {
            self.entries.pop_front();
        }
        self.entries.push_back(Entry {
            at,
            interval,
            sample,
        });
    }

    pub fn latest(&self) -> &T {
        &self
            .entries
            .back()
            .expect("a dashboard requires a sample")
            .sample
    }

    pub fn series(&self, value: impl Fn(&T) -> Option<f64>) -> Vec<(f64, Option<f64>)> {
        let mut points = Vec::with_capacity(self.entries.len());
        let Some(last) = self.entries.back() else {
            return points;
        };
        for entry in &self.entries {
            let x = -(last.at - entry.at).as_secs_f64();
            if entry.interval.is_none() {
                if let Some(&(previous_x, Some(_))) = points.last() {
                    points.push(((previous_x + x) / 2.0, None));
                }
            }
            points.push((x, value(&entry.sample)));
        }
        points
    }
}
