use ratatui::{
    layout::{Margin, Rect},
    style::Color,
    symbols::Marker,
    widgets::{Axis, Chart, Dataset, GraphType, Sparkline},
    Frame,
};

use super::{
    gib, memory_labels, power_label, power_reading, unit, Gpu, Metric, State, MUTED, TEMP, UTIL,
    VRAM, WATTS,
};
use crate::widgets::{pair, spark_bins, split_x, split_y};

type Reading<'a> = (&'a str, String, Metric, Option<f64>, Color);

pub(super) fn readings(gpu: &Gpu) -> [Reading<'_>; 4] {
    [
        (
            "Utilization",
            unit(gpu.utilization, "%"),
            Metric::Utilization,
            Some(100.),
            UTIL,
        ),
        (
            memory_labels(gpu).1,
            gib(gpu.memory_used),
            Metric::Memory,
            gpu.memory_total.map(|n| n as f64),
            VRAM,
        ),
        (
            power_label(gpu),
            power_reading(gpu),
            Metric::Power,
            gpu.power_limit,
            WATTS,
        ),
        (
            "Temperature",
            unit(gpu.temperature, "°C"),
            Metric::Temperature,
            Some(100.),
            TEMP,
        ),
    ]
}

pub(super) fn scale(limit: Option<f64>, points: &[(f64, Option<f64>)]) -> f64 {
    points
        .iter()
        .filter_map(|(_, v)| *v)
        .fold(limit.unwrap_or(1.).max(1.), f64::max)
}

pub(super) fn histories(frame: &mut Frame, area: Rect, state: &State, gpu: &Gpu) {
    let (graphs, axis) = split_y(area, area.height.saturating_sub(1));
    let (upper, lower) = split_y(graphs, graphs.height.div_ceil(2));
    let (top_left, top_right) = split_x(upper, upper.width / 2);
    let (bottom_left, bottom_right) = split_x(lower, lower.width / 2);
    for ((label, value, metric, max, color), cell) in
        readings(gpu)
            .into_iter()
            .zip([top_left, top_right, bottom_left, bottom_right])
    {
        let cell = cell.inner(Margin::new(1, 0));
        let (title, graph) = split_y(cell, 1);
        pair(frame, title, label, &value, color);
        let points = state.series(gpu.index, metric);
        let max = scale(max, &points);
        plot(frame, graph, &points, max, color, state.blocks);
    }
    let (left, right) = split_x(axis, axis.width / 2);
    for area in [left, right] {
        pair(frame, area.inner(Margin::new(1, 0)), "−60s", "now", MUTED);
    }
}

fn plot(
    frame: &mut Frame,
    area: Rect,
    points: &[(f64, Option<f64>)],
    max: f64,
    color: Color,
    blocks: bool,
) {
    if area.is_empty() {
        return;
    }
    if blocks {
        let height = u64::from(area.height) * 8;
        let bars = spark_bins(points, usize::from(area.width))
            .into_iter()
            .map(|v| {
                // Keep an observed zero visible at the baseline. Missing readings are blank.
                v.map(|v| ((v / max).clamp(0., 1.) * height as f64).round().max(1.) as u64)
            });
        frame.render_widget(
            Sparkline::default()
                .data(bars)
                .max(height)
                .style(color)
                .absent_value_symbol(" "),
            area,
        );
    } else {
        let runs: Vec<Vec<_>> = points
            .split(|(_, value)| value.is_none())
            .filter(|r| !r.is_empty())
            .map(|r| r.iter().filter_map(|&(x, y)| y.map(|y| (x, y))).collect())
            .collect();
        let data = runs
            .iter()
            .map(|r| {
                Dataset::default()
                    .data(r)
                    .marker(Marker::Braille)
                    .style(color)
                    .graph_type(if r.len() == 1 {
                        GraphType::Scatter
                    } else {
                        GraphType::Line
                    })
            })
            .collect();
        frame.render_widget(
            Chart::new(data)
                .x_axis(Axis::default().bounds([-60., 0.]))
                .y_axis(Axis::default().bounds([0., max])),
            area,
        );
    }
}
