use super::{Gpu, Process};
use std::time::Duration;

// Match the existing four-device Python mock and the approved design fixture.
pub fn sample(at: Duration) -> Vec<Gpu> {
    let elapsed = at.as_secs_f64() + 20.;
    (0..4)
        .map(|index| {
            let phase = elapsed + f64::from(index) * 1.7;
            let util = (50. + 38. * (phase / 2.4).sin() + 9. * (phase * 1.6).sin()) as u32;
            let capacity = if index % 2 == 0 {
                48_u64 << 30
            } else {
                24_u64 << 30
            };
            let fraction =
                (f64::from(util) * 0.72 + 12. * (phase / 4.).sin() + 10.).clamp(8., 94.) / 100.;
            let used = (capacity as f64 * fraction) as u64;
            let limit = if index % 2 == 0 { 450. } else { 300. };
            let fan = (25. + f64::from(util) * 0.58) as u32;
            let count = 1 + usize::from(util > 45) + usize::from(util > 75);
            let jobs = [
                ("python", "python train.py --config experiments/llm.yaml"),
                ("torchrun", "torchrun --nproc-per-node 4 finetune.py"),
                ("python", "python serve.py --model checkpoint/latest"),
            ];
            let processes = jobs
                .iter()
                .take(count)
                .enumerate()
                .map(|(i, (name, command))| Process {
                    pid: 24161 + index * 100 + i as u32,
                    kind: "compute".into(),
                    name: (*name).into(),
                    command: (*command).into(),
                    memory: Some((used as f64 / count as f64 * (1. - i as f64 * 0.18)) as u64),
                })
                .collect();
            Gpu {
                index,
                name: format!("Mock RTX {}", 6000 + index * 100),
                uuid: Some(format!("GPU-mock-{index:04}-xtop")),
                driver: Some("555.99".into()),
                cuda: Some("12.5".into()),
                compute_capability: Some("9.0".into()),
                utilization: Some(util),
                memory_total: Some(capacity),
                memory_used: Some(used),
                memory_free: Some(capacity - used),
                power: Some(45. + limit * f64::from(util) / 118.),
                power_limit: Some(limit),
                temperature: Some((39. + f64::from(util) * 0.42) as u32),
                fan: Some(fan),
                fan_rpm: Some(900 + fan * 28),
                p_state: Some(if util > 65 { "P0" } else { "P2" }.into()),
                graphics_clock: Some(1410 + util * 10),
                sm_clock: Some(1380 + util * 10),
                memory_clock: Some(9501),
                pcie_tx: Some(256 + util * 31 + index * 128),
                pcie_rx: Some(512 + util * 49 + index * 192),
                pcie_gen: Some("Gen4".into()),
                pcie_width: Some("x16".into()),
                uptime: Some(elapsed as u64),
                ecc_errors: Some(0),
                performance_cap: Some("None".into()),
                processes: Some(processes),
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn design_fixture_matches_last_sample_of_initial_mock_history() {
        let cards = sample(Duration::from_secs(60));
        let load: Vec<_> = cards
            .iter()
            .map(|g| (g.utilization.unwrap(), g.processes.as_ref().unwrap().len()))
            .collect();
        assert_eq!(load, [(92, 3), (60, 2), (51, 2), (12, 1)]);
    }
}
