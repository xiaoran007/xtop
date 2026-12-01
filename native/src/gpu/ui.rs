mod charts;
mod details;
mod processes;

use std::fmt::Display;

use ratatui::{
    layout::{Margin, Rect},
    style::{Color, Style},
    text::{Line, Span},
    widgets::Block,
    Frame,
};

use super::{Gpu, JetsonInfo, Metric, Page, State};
use crate::widgets::{bold, pair, panel, spark, split_x, split_y};

const TEXT: Color = Color::Rgb(220, 231, 223);
const MUTED: Color = Color::Rgb(164, 184, 173);
const SELECTED: Color = Color::Rgb(155, 242, 183);
const UTIL: Color = Color::Rgb(105, 213, 225);
const VRAM: Color = Color::Rgb(237, 202, 120);
const WATTS: Color = Color::Rgb(228, 164, 209);
const TEMP: Color = Color::Rgb(135, 218, 162);
const NA: &str = "n/a";
const GIB: f64 = 1_073_741_824.0;

fn unit<T: Display>(value: Option<T>, suffix: &str) -> String {
    value.map_or_else(|| NA.into(), |v| format!("{v}{suffix}"))
}

fn gib(bytes: Option<u64>) -> String {
    bytes.map_or_else(|| NA.into(), |v| format!("{:.1} GiB", v as f64 / GIB))
}

fn watts(value: Option<f64>) -> String {
    value.map_or_else(|| NA.into(), |w| format!("{w:.0} W"))
}

fn power_reading(gpu: &Gpu) -> String {
    if gpu.jetson.is_some() {
        gpu.power.map_or_else(|| NA.into(), |w| format!("{w:.1} W"))
    } else {
        watts(gpu.power)
    }
}

fn power_label(gpu: &Gpu) -> &str {
    let Some(jetson) = &gpu.jetson else {
        return "Power";
    };
    match jetson.rail.as_deref() {
        Some("VDD_IN" | "POM_5V_IN") => "Board input",
        Some("VDD_CPU_GPU_CV") => "CPU+GPU+CV",
        Some("VDD_CPU_GPU") => "CPU+GPU",
        Some("VDD_GPU_SOC") => "GPU+SoC",
        Some("VDD_GPU" | "GPU" | "VDD_SYS_GPU" | "POM_5V_GPU") => "GPU rail",
        Some(label) => label,
        None if jetson.sysfs => "Rail power",
        None => "NVML power",
    }
}

fn memory_labels(gpu: &Gpu) -> (&'static str, &'static str) {
    match &gpu.jetson {
        Some(jetson) if jetson.shared_ram => ("System RAM", "Host RAM used"),
        Some(_) => ("GPU memory", "GPU memory used"),
        None => ("VRAM", "VRAM used"),
    }
}

fn name(gpu: &Gpu) -> &str {
    gpu.name.strip_prefix("NVIDIA ").unwrap_or(&gpu.name)
}

pub fn draw(frame: &mut Frame, state: &State, interval: &str, mock: bool) {
    let screen = frame.area();
    frame.render_widget(
        Block::new().style(Style::default().bg(Color::Black).fg(TEXT)),
        screen,
    );
    let (header, rest) = split_y(screen, 1);
    let (body, footer) = split_y(rest, rest.height.saturating_sub(1));

    let Some(gpu) = state.gpus.get(state.selected) else {
        frame.render_widget(Line::from("No NVIDIA GPUs available."), body);
        return;
    };
    let platform = if gpu.jetson.is_some() {
        "Jetson"
    } else {
        "NVIDIA"
    };
    let source = if mock {
        "Simulated"
    } else if gpu.jetson.as_ref().is_some_and(|board| board.sysfs) {
        "sysfs"
    } else {
        "NVML"
    };
    let status = format!("{source}  ·  {interval} ");
    let (title, info) = split_x(header, header.width.saturating_sub(status.len() as u16));
    frame.render_widget(
        Line::from(vec![
            Span::styled(" xtop  ", bold(UTIL)),
            Span::styled(
                format!("{platform} / GPU {}  {}", gpu.index, name(gpu)),
                bold(TEXT),
            ),
        ]),
        title,
    );
    frame.render_widget(Line::styled(status, MUTED).right_aligned(), info);

    let hints = if state.page == Page::Processes {
        [
            "←→ GPU   ↑↓ Process   PgUp/PgDn   [g] Overview   [d] Device   [r] Refresh   [q] Quit",
            "←→ GPU  ↑↓ Process  PgUp/PgDn  [g] Overview  [r] Refresh  [q] Quit",
            "←→ GPU  ↑↓ PID  g Overview  r Rate  q Quit",
        ]
    } else {
        ["←→ / 1–9 Select GPU   [g] Overview   [d] Device details   [p] My processes   [s] Graph style   [r] Refresh   [q] Quit",
         "←→/1–9 GPU  [g] Overview [d] Device [p] Procs [s] Style [r] Refresh [q] Quit",
         "←→ GPU  g/d/p Views  s Style  r Rate  q Quit"]
    };
    let keys = hints
        .into_iter()
        .find(|s| Line::from(*s).width() <= usize::from(footer.width))
        .unwrap_or("g/d/p  r Rate  q Quit");
    frame.render_widget(Line::styled(keys, MUTED), footer);

    match state.page {
        Page::Overview => overview(frame, body, state, gpu),
        Page::Details => details::page(frame, body, state, gpu),
        Page::Processes => processes::page(frame, body, gpu, state.scroll),
    }
}

fn overview(frame: &mut Frame, body: Rect, state: &State, gpu: &Gpu) {
    if body.width < 72 || body.height < 20 {
        compact(frame, body, state, gpu);
        return;
    }
    let wide = body.width >= 100 && body.height >= 25;
    let (cards, rest) = split_y(body, if wide { 7 } else { 6 });
    switcher(frame, cards, state, wide);
    let jobs_height = if wide { 7 } else { 6 };
    let (middle, jobs) = split_y(rest, rest.height.saturating_sub(jobs_height));
    let graph_share = if wide { 65 } else { 64 };
    let (history, device) = split_x(middle, (u32::from(middle.width) * graph_share / 100) as u16);
    let history = panel(
        frame,
        history,
        &format!("HISTORY  GPU {}  /  60s", gpu.index),
    );
    charts::histories(frame, history, state, gpu);
    let device = panel(frame, device, &format!("DEVICE  GPU {}", gpu.index));
    details::summary(frame, device.inner(Margin::new(1, 0)), gpu, wide);
    processes::overview(frame, jobs, gpu);
}

fn switcher(frame: &mut Frame, area: Rect, state: &State, wide: bool) {
    let count = state.gpus.len();
    let capacity =
        usize::from((area.width.saturating_sub(2) / if wide { 26 } else { 18 }).max(1)).min(count);
    let start = (state.selected / capacity * capacity).min(count - capacity);
    let range = if capacity < count {
        format!("   {}–{} / {count}", start + 1, start + capacity)
    } else {
        String::new()
    };
    let inside = panel(frame, area, &format!("OVERVIEW  GPU SWITCHER{range}"));
    for (i, g) in state.gpus[start..start + capacity].iter().enumerate() {
        let x = usize::from(inside.width) * i / capacity;
        let end = usize::from(inside.width) * (i + 1) / capacity;
        let card = Rect::new(
            inside.x + x as u16,
            inside.y,
            (end - x) as u16,
            inside.height,
        );
        let selected = start + i == state.selected;
        let title = format!(
            "{}GPU {}{}",
            if selected { "▸ " } else { "" },
            g.index,
            if wide {
                format!("  {}", name(g))
            } else {
                String::new()
            }
        );
        let inner = if selected {
            let block = Block::bordered()
                .border_style(SELECTED)
                .title(Span::styled(format!(" {title} "), bold(SELECTED)));
            let inner = block.inner(card);
            frame.render_widget(block, card);
            inner
        } else {
            panel(frame, card, &title)
        }
        .inner(Margin::new(1, 0));

        let (row, rest) = split_y(inner, 1);
        let points = state.series(g.index, Metric::Utilization);
        pair(
            frame,
            row,
            if wide { "Busy" } else { "GPU" },
            &unit(g.utilization, "%"),
            UTIL,
        );
        let memory_row = if wide {
            let (line, memory) = split_y(rest, 1);
            spark(frame, line, &points, 100., UTIL);
            memory
        } else {
            let (_, trace) = split_x(row, 4);
            let (trace, _) = split_x(trace, trace.width.saturating_sub(5));
            spark(frame, trace, &points, 100., UTIL);
            rest
        };
        let used = g
            .memory_used
            .map_or_else(|| NA.into(), |v| format!("{:.1}", v as f64 / GIB));
        let cap = g.memory_total.map_or_else(
            || NA.into(),
            |v| {
                format!("{:.1}", v as f64 / GIB)
                    .trim_end_matches(".0")
                    .to_owned()
            },
        );
        let memory = if g.memory_total.is_none() && g.memory_used.is_none() {
            NA.to_string()
        } else {
            format!("{used}/{cap}{}", if wide { " GiB" } else { "G" })
        };
        pair(frame, memory_row, memory_labels(g).0, &memory, VRAM);
    }
}

fn compact(frame: &mut Frame, area: Rect, state: &State, gpu: &Gpu) {
    let (metrics, jobs) = split_y(area, area.height.min(10));
    let content = panel(
        frame,
        metrics,
        &format!("GPU {}  /  {} devices", gpu.index, state.gpus.len()),
    );
    let content = content.inner(Margin::new(1, 0));
    let mut rows = content.rows();
    for (label, val, metric, max, color) in charts::readings(gpu) {
        let Some(row) = rows.next() else { break };
        pair(frame, row, label, &val, color);
        if content.height >= 8 {
            let series = state.series(gpu.index, metric);
            spark(
                frame,
                rows.next().unwrap_or_default(),
                &series,
                charts::scale(max, &series),
                color,
            );
        }
    }
    if jobs.height >= 3 {
        processes::overview(frame, jobs, gpu);
    }
}

#[cfg(test)]
mod tests;
