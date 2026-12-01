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
                jetson: None,
            }
        })
        .collect()
}

pub fn jetson(at: Duration) -> Vec<Gpu> {
    let t = at.as_secs_f64();
    let load = (52. + 28. * (t / 5.).sin() + 11. * (t / 1.7).sin()) as u32;
    let total = 8 << 30;
    let used = ((3.2 + 0.35 * (t / 8.).sin()) * (1_u64 << 30) as f64) as u64;
    vec![Gpu {
        name: "Jetson Orin Nano".into(),
        driver: Some("L4T 36.4.3".into()),
        cuda: Some("12.6".into()),
        compute_capability: Some("8.7".into()),
        utilization: Some(load),
        memory_used: Some(used),
        memory_total: Some(total),
        memory_free: Some(total - used),
        power: Some(3.5 + 0.065 * f64::from(load)),
        temperature: Some(39 + load / 8),
        graphics_clock: Some(306 + 3 * load),
        memory_clock: Some(2133),
        fan: Some(32),
        fan_rpm: Some(1500),
        uptime: Some(3700 + t as u64),
        processes: Some(vec![Process {
            pid: 24161,
            kind: "jetson".into(),
            name: "python".into(),
            command: "python inference.py --camera 0".into(),
            memory: None,
        }]),
        jetson: Some(super::JetsonInfo {
            rail: Some("VDD_IN".into()),
            power_mode: Some("15W".into()),
            shared_ram: true,
            sysfs: true,
        }),
        ..Gpu::default()
    }]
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
