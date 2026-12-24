use std::time::Duration;

use ratatui::{backend::TestBackend, Terminal};

use super::*;
use crate::gpu::Process;

fn sample(index: u32, count: usize) -> Gpu {
    let processes = (0..count)
        .map(|n| Process {
            pid: 1000 + n as u32,
            kind: "compute".into(),
            name: "python".into(),
            command: format!("python train.py --rank {n}"),
            memory: Some(1 << 30),
        })
        .collect();
    Gpu {
        index,
        name: format!("NVIDIA Test GPU {index}"),
        uuid: Some(format!("GPU-uuid-{index}")),
        utilization: Some(95),
        temperature: Some(71),
        power: Some(220.),
        power_limit: Some(300.),
        memory_used: Some(5 << 30),
        memory_total: Some(24 << 30),
        pcie_rx: Some(2048),
        pcie_tx: Some(512),
        processes: Some(processes),
        ..Gpu::default()
    }
}

fn render(w: u16, h: u16, state: &State) -> Vec<String> {
    render_source(w, h, state, true)
}

fn render_source(w: u16, h: u16, state: &State, mock: bool) -> Vec<String> {
    let mut terminal = Terminal::new(TestBackend::new(w, h)).unwrap();
    terminal.draw(|f| draw(f, state, "2s", mock)).unwrap();
    let buffer = terminal.backend().buffer();
    (0..h)
        .map(|y| (0..w).map(|x| buffer[(x, y)].symbol()).collect())
        .collect()
}

#[test]
fn jetson_sysfs_uses_board_measurements_on_every_page() {
    let mut board = sample(0, 2);
    board.name = "NVIDIA Jetson Orin Nano".into();
    board.jetson = Some(JetsonInfo {
        rail: Some("VDD_IN".into()),
        power_mode: Some("15W".into()),
        shared_ram: true,
        sysfs: true,
    });
    board.power = Some(7.5);
    board.power_limit = None;
    board.memory_free = Some(19 << 30);
    let mut state = State::default();
    state.record(Duration::ZERO, vec![board], false).unwrap();
    for (width, height) in [(80, 24), (120, 30), (48, 18)] {
        let rows = render_source(width, height, &state, false);
        assert!(rows[0].contains("Jetson / GPU 0") && rows[0].contains("sysfs"));
        let text = rows.join("\n");
        for label in ["Host RAM used", "Board input", "7.5 W", "MY PROCESSES"] {
            assert!(text.contains(label), "{label}\n{text}");
        }
        assert!(!text.contains("VRAM"));
        if width >= 80 {
            for label in ["System RAM", "Power rail", "VDD_IN", "Board mode", "15W"] {
                assert!(text.contains(label), "{label}\n{text}");
            }
        }
    }

    state.page = Page::Details;
    let details = render(80, 24, &state).join("\n");
    for label in [
        "SHARED SYSTEM RAM",
        "RAM available",
        "19.0 GiB",
        "Board mode",
        "15W",
        "VDD_IN",
        "EMC clock",
    ] {
        assert!(details.contains(label), "{label}\n{details}");
    }
    assert!(!details.contains("Thermal health") && !details.contains("Power limit"));

    state.page = Page::Processes;
    let processes = render(80, 24, &state).join("\n");
    assert!(processes.contains("COMMAND DETAILS") && processes.contains("train.py"));
    assert!(!processes.contains("VRAM") && !processes.contains("GiB"));

    let g = &mut state.gpus[0];
    for (rail, label) in [
        ("VDD_GPU", "GPU rail"),
        ("VDD_CPU_GPU_CV", "CPU+GPU+CV"),
        ("VDD_GPU_SOC", "GPU+SoC"),
    ] {
        g.jetson.as_mut().unwrap().rail = Some(rail.into());
        assert_eq!(power_label(g), label);
    }
}

#[test]
fn jetson_nvml_uses_device_memory_and_allocations() {
    let mut gpu = sample(0, 1);
    gpu.jetson = Some(JetsonInfo {
        shared_ram: false,
        sysfs: false,
        rail: None,
        power_mode: None,
    });
    let mut state = State::default();
    state.record(Duration::ZERO, vec![gpu], false).unwrap();
    let screen = render_source(120, 30, &state, false).join("\n");
    for label in ["Jetson / GPU 0", "NVML", "GPU memory used", "GPU alloc"] {
        assert!(screen.contains(label), "{label}\n{screen}");
    }
    assert!(!screen.contains("System RAM"));
    state.page = Page::Details;
    let details = render_source(80, 24, &state, false).join("\n");
    assert!(details.contains("GPU memory free") && details.contains("GPU memory capacity"));
    let board = state.gpus[0].jetson.as_mut().unwrap();
    board.shared_ram = true;
    board.power_mode = Some("MAXN".into());
    let details = render_source(80, 24, &state, false).join("\n");
    for label in ["SHARED SYSTEM RAM", "RAM available", "Board mode", "MAXN"] {
        assert!(details.contains(label), "{label}\n{details}");
    }
    state.page = Page::Processes;
    assert!(render_source(80, 24, &state, false)
        .join("\n")
        .contains("GPU alloc"));
}

#[test]
fn classic_layout_keeps_four_histories_and_processes_on_screen() {
    let mut state = State::default();
    let gpus: Vec<_> = (0..4).map(|id| sample(id, 3)).collect();
    for at in [0, 20, 40, 60] {
        state
            .record(Duration::from_secs(at), gpus.clone(), false)
            .unwrap();
    }
    for (w, h) in [(80, 24), (120, 30)] {
        for blocks in [false, true] {
            state.blocks = blocks;
            let rows = render(w, h, &state);
            assert!(rows[0].contains("Simulated") && rows[0].contains("2s"));
            assert!(rows[1].contains("OVERVIEW"));
            for i in 0..4 {
                assert!(rows[2].contains(&format!("GPU {i}")));
            }
            let split = if w == 80 { 7 } else { 8 };
            assert!(
                rows[split].contains("HISTORY  GPU 0") && rows[split].contains("DEVICE  GPU 0")
            );
            let screen = rows.join("\n");
            for value in [
                "Utilization",
                "VRAM used",
                "Power",
                "Temperature",
                "MY PROCESSES",
                "python train.py --rank 2",
                "−60s",
                "now",
                "[q] Quit",
            ] {
                assert!(screen.contains(value), "missing {value}\n{screen}");
            }
            let chart_cells = rows[split + 1..h as usize - 8]
                .iter()
                .flat_map(|s| s.chars());
            let found = if blocks {
                chart_cells.clone().any(|c| ('▁'..='█').contains(&c))
            } else {
                chart_cells
                    .clone()
                    .any(|c| ('\u{2801}'..='\u{28ff}').contains(&c))
            };
            assert!(found, "missing chart markers\n{screen}");
        }
    }
}

#[test]
fn selected_gpu_stays_in_view_and_overflow_processes_are_reachable() {
    let mut state = State::default();
    state
        .record(
            Duration::ZERO,
            (0..12).map(|id| sample(id, 25)).collect(),
            false,
        )
        .unwrap();
    state.selected = 11;
    let overview = render(80, 24, &state);
    assert!(overview[2].contains("▸ GPU 11"));
    assert!(!overview[2].contains("GPU 0"));
    assert!(overview.join("\n").contains("1–3 of 25"));
    state.page = Page::Processes;
    state.scroll = 24;
    let page = render(80, 24, &state).join("\n");
    assert!(
        page.contains("COMMAND DETAILS  /  PID 1024") && page.contains("python train.py --rank 24")
    );
    assert!(!page.contains("python train.py --rank 0"));
}

#[test]
fn unavailable_metrics_and_processes_do_not_claim_zero() {
    let mut state = State::default();
    state
        .record(Duration::ZERO, vec![Gpu::default()], false)
        .unwrap();
    for (width, height) in [(80, 24), (48, 18), (20, 8)] {
        assert!(render(width, height, &state).join("\n").contains("n/a"));
    }
    assert!(render(80, 24, &state)
        .join("\n")
        .contains("Process information unavailable"));
    state.gpus[0].processes = Some(Vec::new());
    assert!(render(80, 24, &state)
        .join("\n")
        .contains("No visible processes"));
    state.page = Page::Details;
    let page = render(80, 24, &state).join("\n");
    for label in [
        "Compute capability",
        "Performance cap",
        "Thermal health",
        "PCIe RX",
        "PCIe TX",
        "ECC errors",
        "Host uptime",
    ] {
        assert!(page.contains(label), "{label}\n{page}");
    }
}
