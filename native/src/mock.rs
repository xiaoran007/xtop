use crate::collector::Snapshot;

#[derive(Default)]
pub struct MockPi {
    tick: u64,
}

impl MockPi {
    pub fn sample(&mut self) -> Snapshot {
        let t = self.tick as f64;
        self.tick += 1;
        let mut cores = Vec::new();
        let mut total = 0.0;
        for index in 0..4 {
            let phase = t * 0.13 + index as f64 * 0.65;
            let busy = 50.0 + 32.0 * phase.sin() + 13.0 * (phase * 2.7).cos();
            total += busy;
            cores.push((format!("cpu{index}"), Some(busy)));
        }
        let cpu = total / cores.len() as f64;
        let total_kib = 4 * 1024 * 1024;
        let used_kib = (total_kib as f64 * (0.43 + 0.08 * (t * 0.08).sin())) as u64;
        Snapshot {
            model: "Raspberry Pi 5 (simulated)".into(),
            cpu: Some(cpu),
            cores,
            memory: Some((used_kib, total_kib)),
            load: Some([cpu / 25.0, 1.8, 1.4]),
            temperature: Some(42.0 + cpu * 0.25),
        }
    }
}
