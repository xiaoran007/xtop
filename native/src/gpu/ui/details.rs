use ratatui::{
    layout::{Margin, Rect},
    text::{Line, Span},
    widgets::{Paragraph, Wrap},
    Frame,
};

use super::{
    charts::scale, gib, memory_labels, name, power_label, power_reading, unit, watts, Gpu,
    JetsonInfo, Metric, State, MUTED, NA, SELECTED, TEMP, TEXT, UTIL, VRAM,
};
use crate::widgets::{bold, pair, panel, spark, split_x, split_y};

fn rate(kibps: Option<u32>) -> String {
    kibps.map_or_else(
        || NA.into(),
        |n| {
            if n < 1024 {
                format!("{n} KiB/s")
            } else {
                format!("{:.1} MiB/s", f64::from(n) / 1024.)
            }
        },
    )
}

fn link(g: &Gpu) -> String {
    match (&g.pcie_gen, &g.pcie_width) {
        (Some(gen), Some(width)) => format!("{gen} {width}"),
        (Some(value), None) | (None, Some(value)) => value.clone(),
        (None, None) => NA.into(),
    }
}

fn fan(g: &Gpu, rpm: bool) -> String {
    if rpm && g.fan_rpm.is_some() {
        format!("{} / {}", unit(g.fan, "%"), unit(g.fan_rpm, " RPM"))
    } else {
        unit(g.fan, "%")
    }
}

fn uptime(seconds: Option<u64>) -> String {
    seconds.map_or_else(
        || NA.into(),
        |s| {
            let days = s / 86_400;
            let clock = format!("{:02}:{:02}:{:02}", s / 3600 % 24, s / 60 % 60, s % 60);
            if days > 0 {
                format!("{days}d {clock}")
            } else {
                clock
            }
        },
    )
}

pub(super) fn summary(frame: &mut Frame, area: Rect, gpu: &Gpu, wide: bool) {
    let mut rows = area.rows();
    if let Some(row) = rows.next() {
        frame.render_widget(Line::styled(name(gpu), bold(SELECTED)), row);
    }
    if wide && (gpu.jetson.is_none() || gpu.uuid.is_some()) {
        if let Some(row) = rows.next() {
            frame.render_widget(Line::styled(gpu.uuid.as_deref().unwrap_or(NA), MUTED), row);
        }
    }
    if let Some(board) = gpu.jetson.as_ref().filter(|board| board.sysfs) {
        let fields = [
            ("Power rail", unit(board.rail.as_deref(), "")),
            ("Board mode", unit(board.power_mode.as_deref(), "")),
            ("GPU clock", unit(gpu.graphics_clock, " MHz")),
            ("EMC clock", unit(gpu.memory_clock, " MHz")),
            ("Fan", fan(gpu, true)),
            ("Driver", unit(gpu.driver.as_deref(), "")),
            ("CUDA", unit(gpu.cuda.as_deref(), "")),
            ("ECC errors", unit(gpu.ecc_errors, "")),
            ("Host uptime", uptime(gpu.uptime)),
        ];
        for ((label, value), row) in fields.into_iter().zip(rows) {
            pair(frame, row, label, &value, TEXT);
        }
        return;
    }
    if let Some(mode) = gpu
        .jetson
        .as_ref()
        .and_then(|board| board.power_mode.as_deref())
    {
        if let Some(row) = rows.next() {
            pair(frame, row, "Board mode", mode, TEXT);
        }
    }
    let fields = [
        (
            if wide { "Driver/CUDA" } else { "Drv/CUDA" },
            format!(
                "{} / {}",
                gpu.driver.as_deref().unwrap_or(NA),
                gpu.cuda.as_deref().unwrap_or(NA)
            ),
        ),
        ("P-state", unit(gpu.p_state.as_deref(), "")),
        ("Graphics", unit(gpu.graphics_clock, " MHz")),
        ("Memory clock", unit(gpu.memory_clock, " MHz")),
        ("Fan", fan(gpu, wide)),
        ("Power limit", watts(gpu.power_limit)),
        ("PCIe link", link(gpu)),
        (
            "PCIe RX/TX",
            format!("{} / {}", rate(gpu.pcie_rx), rate(gpu.pcie_tx)),
        ),
        ("ECC errors", unit(gpu.ecc_errors, "")),
        ("Perf. cap", unit(gpu.performance_cap.as_deref(), "")),
    ];
    for ((label, val), row) in fields.iter().zip(rows) {
        pair(frame, row, label, val, TEXT);
    }
}

pub(super) fn page(frame: &mut Frame, area: Rect, state: &State, g: &Gpu) {
    let (identity, lower) = split_y(area, 5);
    let inner = panel(
        frame,
        identity,
        &format!("DEVICE DETAILS  /  GPU {}", g.index),
    )
    .inner(Margin::new(1, 0));
    let mut lines = inner.rows();
    frame.render_widget(
        Line::styled(&*g.name, bold(SELECTED)),
        lines.next().unwrap_or_default(),
    );
    if g.jetson.is_none() || g.uuid.is_some() {
        frame.render_widget(
            Line::styled(g.uuid.as_deref().unwrap_or(NA), MUTED),
            lines.next().unwrap_or_default(),
        );
    }
    frame.render_widget(
        Line::from(format!(
            "Driver {}   CUDA {}   Compute capability {}",
            g.driver.as_deref().unwrap_or(NA),
            g.cuda.as_deref().unwrap_or(NA),
            g.compute_capability.as_deref().unwrap_or(NA)
        )),
        lines.next().unwrap_or_default(),
    );

    if let Some(board) = g.jetson.as_ref().filter(|board| board.sysfs) {
        sysfs_details(frame, lower, g, board);
        return;
    }
    let perf_cap = Line::from(vec![
        Span::styled(" Performance cap  ", MUTED),
        Span::styled(g.performance_cap.as_deref().unwrap_or(NA), TEXT),
    ]);
    let cap_rows = perf_cap
        .width()
        .div_ceil(usize::from(area.width.max(1)))
        .min(3) as u16;
    let (groups, cap) = split_y(lower, lower.height.saturating_sub(cap_rows));
    frame.render_widget(Paragraph::new(perf_cap).wrap(Wrap { trim: true }), cap);
    let (board, memory) = split_x(groups, groups.width / 2);
    let board = panel(frame, board, "BOARD").inner(Margin::new(1, 0));
    let health = g
        .temperature
        .map(|t| {
            if t < 80 {
                "OK"
            } else if t < 90 {
                "WARN"
            } else {
                "HOT"
            }
        })
        .unwrap_or(NA);
    let fields = [
        ("Utilization", unit(g.utilization, "%"), UTIL),
        (
            power_label(g),
            format!("{} / {}", power_reading(g), watts(g.power_limit)),
            TEXT,
        ),
        ("Temperature", unit(g.temperature, "°C"), TEMP),
        match &g.jetson {
            Some(jetson) => ("Board mode", unit(jetson.power_mode.as_deref(), ""), TEXT),
            None => ("Thermal health", health.into(), TEXT),
        },
        ("Fan", fan(g, true), TEXT),
        ("Power state", unit(g.p_state.as_deref(), ""), TEXT),
        ("Graphics clock", unit(g.graphics_clock, " MHz"), TEXT),
        ("SM clock", unit(g.sm_clock, " MHz"), TEXT),
        ("Memory clock", unit(g.memory_clock, " MHz"), TEXT),
        ("Host uptime", uptime(g.uptime), TEXT),
    ];
    for ((label, val, color), row) in fields.iter().zip(board.rows()) {
        pair(frame, row, label, val, *color);
    }

    let shared = g.jetson.as_ref().is_some_and(|board| board.shared_ram);
    let title = if shared {
        "SHARED SYSTEM RAM / PCIe"
    } else {
        "MEMORY / PCIe"
    };
    let memory = panel(frame, memory, title).inner(Margin::new(1, 0));
    let mut rows = memory.rows();
    let capacity = format!("{} capacity", memory_labels(g).0);
    let free = if shared {
        "RAM available".into()
    } else {
        format!("{} free", memory_labels(g).0)
    };
    let fields = [
        (memory_labels(g).1, gib(g.memory_used), VRAM),
        (free.as_str(), gib(g.memory_free), VRAM),
        (capacity.as_str(), gib(g.memory_total), VRAM),
        ("PCIe link", link(g), TEXT),
        ("ECC errors", unit(g.ecc_errors, ""), TEXT),
        (
            "My processes",
            unit(g.processes.as_ref().map(Vec::len), ""),
            TEXT,
        ),
        (
            "Compute clients",
            unit(
                g.processes
                    .as_ref()
                    .map(|p| p.iter().filter(|p| p.kind == "compute").count()),
                "",
            ),
            TEXT,
        ),
    ];
    for ((label, val, color), row) in fields.iter().zip(rows.by_ref()) {
        pair(frame, row, label, val, *color);
    }
    for (label, value, metric) in [
        ("PCIe RX", g.pcie_rx, Metric::PcieRx),
        ("PCIe TX", g.pcie_tx, Metric::PcieTx),
    ] {
        if let Some(row) = rows.next() {
            pair(frame, row, label, &rate(value), TEXT);
        }
        if memory.height >= 11 {
            if let Some(row) = rows.next() {
                let points = state.series(g.index, metric);
                spark(frame, row, &points, scale(None, &points), UTIL);
            }
        }
    }
}

fn sysfs_details(frame: &mut Frame, area: Rect, gpu: &Gpu, jetson: &JetsonInfo) {
    let (board, memory) = split_x(area, area.width / 2);
    let board = panel(frame, board, "BOARD").inner(Margin::new(1, 0));
    let fields = [
        ("Utilization", unit(gpu.utilization, "%")),
        (power_label(gpu), power_reading(gpu)),
        ("Power rail", unit(jetson.rail.as_deref(), "")),
        ("Board mode", unit(jetson.power_mode.as_deref(), "")),
        ("GPU temperature", unit(gpu.temperature, "°C")),
        ("Fan", fan(gpu, true)),
        ("GPU clock", unit(gpu.graphics_clock, " MHz")),
        ("Host uptime", uptime(gpu.uptime)),
    ];
    for ((label, value), row) in fields.into_iter().zip(board.rows()) {
        pair(frame, row, label, &value, TEXT);
    }
    let memory = panel(frame, memory, "SHARED SYSTEM RAM").inner(Margin::new(1, 0));
    let fields = [
        ("RAM used", gib(gpu.memory_used), VRAM),
        ("RAM available", gib(gpu.memory_free), VRAM),
        ("RAM capacity", gib(gpu.memory_total), VRAM),
        ("EMC clock", unit(gpu.memory_clock, " MHz"), TEXT),
        ("ECC errors", unit(gpu.ecc_errors, ""), TEXT),
        (
            "My GPU clients",
            unit(gpu.processes.as_ref().map(Vec::len), ""),
            TEXT,
        ),
    ];
    for ((label, value, color), row) in fields.into_iter().zip(memory.rows()) {
        pair(frame, row, label, &value, color);
    }
}
