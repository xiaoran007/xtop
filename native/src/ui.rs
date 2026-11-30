use std::collections::VecDeque;

use ratatui::{
    layout::{Constraint, Layout, Rect},
    style::{Color, Modifier, Style},
    symbols::Marker,
    text::{Line, Span},
    widgets::{Axis, Block, Chart, Dataset, GraphType, Paragraph},
    Frame,
};

use crate::collector::Snapshot;

pub const HISTORY_SAMPLES: usize = 60;
const CPU_COLOR: Color = Color::Cyan;

fn bold() -> Style {
    Style::default().add_modifier(Modifier::BOLD)
}

fn percent(value: Option<f64>) -> String {
    value.map_or_else(|| "n/a".into(), |v| format!("{v:.0}%"))
}

fn panel(title: &str) -> Block<'_> {
    Block::bordered()
        .border_style(Color::DarkGray)
        .title(Span::styled(title, bold()))
}

pub fn draw(frame: &mut Frame, sample: &Snapshot, history: &VecDeque<Option<f64>>) {
    let [header, body] =
        Layout::vertical([Constraint::Length(1), Constraint::Fill(1)]).areas(frame.area());
    let key_width = if header.width >= 30 { 7 } else { 0 };
    let [model, key] =
        Layout::horizontal([Constraint::Fill(1), Constraint::Length(key_width)]).areas(header);
    frame.render_widget(
        Line::from(vec![
            Span::styled(" xtop  ", bold().fg(CPU_COLOR)),
            Span::styled(&*sample.model, bold()),
        ]),
        model,
    );
    frame.render_widget(Line::from("q Quit").right_aligned(), key);

    let system = system_lines(sample);
    let side_by_side = body.width >= 68;
    if body.width < 40 || body.height < if side_by_side { 11 } else { 15 } {
        let mut lines = vec![Line::styled(
            format!("CPU   {}", percent(sample.cpu)),
            bold(),
        )];
        lines.extend(system);
        for (name, usage) in &sample.cores {
            lines.push(Line::from(format!("{name:<6}{}", percent(*usage))));
        }
        frame.render_widget(Paragraph::new(lines), body);
        return;
    }

    let core_width = if side_by_side {
        body.width / 2
    } else {
        body.width
    };
    let core_rows = sample.cores.len().div_ceil(core_columns(core_width));
    let core_height = (core_rows + 2).min(usize::from(body.height)) as u16;
    let system_height = system.len() as u16 + 2;
    let details_height = if side_by_side {
        core_height.max(system_height).min(body.height / 2)
    } else {
        (core_height + system_height).min(body.height - 5)
    };
    let [chart, details] =
        Layout::vertical([Constraint::Fill(1), Constraint::Length(details_height)]).areas(body);
    let [cores, info] = if side_by_side {
        Layout::horizontal([Constraint::Length(core_width), Constraint::Fill(1)]).areas(details)
    } else {
        Layout::vertical([Constraint::Fill(1), Constraint::Length(system_height)]).areas(details)
    };
    draw_history(frame, chart, sample.cpu, history);
    draw_cores(frame, cores, &sample.cores);
    frame.render_widget(Paragraph::new(system).block(panel(" System ")), info);
}

fn system_lines(sample: &Snapshot) -> Vec<Line<'static>> {
    let memory = sample.memory.map_or_else(
        || "n/a".into(),
        |(used, total)| {
            let (scale, unit) = if total >= 1024 * 1024 {
                (1024.0 * 1024.0, "GiB")
            } else {
                (1024.0, "MiB")
            };
            format!(
                "{:.1} / {:.1} {unit}",
                used as f64 / scale,
                total as f64 / scale
            )
        },
    );
    let temperature = sample
        .temperature
        .map_or_else(|| "n/a".into(), |v| format!("{v:.1}°C"));
    let load = sample
        .load
        .map_or_else(|| "n/a".into(), |[a, b, c]| format!("{a:.2} {b:.2} {c:.2}"));
    [
        ("Memory", memory),
        ("CPU temp", temperature),
        ("Load 1/5/15m", load),
    ]
    .into_iter()
    .map(|(label, value)| {
        Line::from(vec![
            Span::raw(format!(" {label:<13}")),
            Span::styled(value, bold()),
        ])
    })
    .collect()
}

fn draw_history(frame: &mut Frame, area: Rect, cpu: Option<f64>, history: &VecDeque<Option<f64>>) {
    // Each contiguous run is a separate line. Leave missing and pre-start samples empty.
    let mut segments = Vec::new();
    let mut run = Vec::new();
    let count = history.len().min(HISTORY_SAMPLES);
    for (i, value) in history.iter().skip(history.len() - count).enumerate() {
        if let Some(value) = value {
            run.push(((HISTORY_SAMPLES - count + i) as f64, *value));
        } else if !run.is_empty() {
            segments.push(std::mem::take(&mut run));
        }
    }
    if !run.is_empty() {
        segments.push(run);
    }
    let datasets = segments
        .iter()
        .map(|points| {
            Dataset::default()
                .data(points)
                .marker(Marker::Braille)
                .style(CPU_COLOR)
                .graph_type(if points.len() == 1 {
                    GraphType::Scatter
                } else {
                    GraphType::Line
                })
        })
        .collect();
    let chart = Chart::new(datasets)
        .block(panel(" CPU history ").title(
            Line::styled(format!(" {} ", percent(cpu)), bold().fg(CPU_COLOR)).right_aligned(),
        ))
        .y_axis(
            Axis::default()
                .bounds([0.0, 100.0])
                .labels(["0%", "50%", "100%"]),
        )
        .x_axis(
            Axis::default()
                .bounds([0.0, (HISTORY_SAMPLES - 1) as f64])
                .labels(["-59s", "now"]),
        );
    frame.render_widget(chart, area);
}

fn core_columns(panel_width: u16) -> usize {
    usize::from((panel_width.saturating_sub(2) / 24).max(1))
}

fn draw_cores(frame: &mut Frame, area: Rect, cores: &[(String, Option<f64>)]) {
    let block = panel(" CPU cores ");
    let inner = block.inner(area);
    let columns = core_columns(area.width).min(cores.len().max(1));
    let visible = columns * usize::from(inner.height);
    let block = if visible < cores.len() {
        block.title(Line::from(format!(" {visible}/{} ", cores.len())).right_aligned())
    } else {
        block
    };
    frame.render_widget(block, area);
    let cell_width = inner.width / columns as u16;
    for (i, (name, usage)) in cores.iter().take(visible).enumerate() {
        let x = inner.x + (i % columns) as u16 * cell_width;
        let y = inner.y + (i / columns) as u16;
        let row = Rect::new(x, y, cell_width, 1);
        let label = format!(" {name:<5} {:>4} ", percent(*usage));
        let width = usize::from(cell_width).saturating_sub(label.len() + 1);
        let mut spans = vec![Span::raw(label)];
        if let Some(value) = usage {
            let filled = (value.clamp(0.0, 100.0) * width as f64 / 100.0).round() as usize;
            spans.push(Span::styled("━".repeat(filled), CPU_COLOR));
            spans.push(Span::styled("─".repeat(width - filled), Color::DarkGray));
        }
        frame.render_widget(Line::from(spans), row);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::{backend::TestBackend, Terminal};

    fn sample(core_count: usize) -> Snapshot {
        Snapshot {
            model: "Raspberry Pi 5 Model B".into(),
            cpu: Some(25.0),
            cores: (0..core_count)
                .map(|i| (format!("cpu{i}"), Some(25.0)))
                .collect(),
            memory: Some((1024 * 1024, 4 * 1024 * 1024)),
            load: Some([0.5, 1.0, 1.2]),
            temperature: Some(42.5),
        }
    }

    fn render(width: u16, height: u16, sample: &Snapshot, history: &[Option<f64>]) -> Vec<String> {
        let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
        terminal
            .draw(|frame| draw(frame, sample, &history.iter().copied().collect()))
            .unwrap();
        let buffer = terminal.backend().buffer();
        (0..height)
            .map(|y| (0..width).map(|x| buffer[(x, y)].symbol()).collect())
            .collect()
    }

    #[test]
    fn ssh_view_fits_cpu_history_and_system_readings_on_first_screen() {
        for (width, height) in [(80, 24), (48, 18), (155, 40)] {
            let screen = render(width, height, &sample(4), &[Some(0.0), Some(25.0)]).join("\n");
            for label in [
                "Raspberry Pi 5",
                "CPU history",
                "cpu3",
                "25%",
                "1.0 / 4.0 GiB",
                "42.5°C",
                "0.50 1.00 1.20",
                "q Quit",
            ] {
                assert!(
                    screen.contains(label),
                    "missing {label} at {width}x{height}\n{screen}"
                );
            }
        }
    }

    #[test]
    fn startup_gaps_and_zero_percent_are_visually_distinct() {
        let rows = render(80, 24, &sample(4), &[Some(0.0), None, Some(100.0)]);
        let points: Vec<_> = rows
            .iter()
            .enumerate()
            .flat_map(|(y, row)| {
                row.chars()
                    .enumerate()
                    .filter(|(_, c)| ('\u{2801}'..='\u{28ff}').contains(c))
                    .map(move |(x, _)| (x, y))
            })
            .collect();
        assert_eq!(points.len(), 2, "isolated samples must not be joined");
        assert!(
            points.iter().all(|(x, _)| *x > 70),
            "samples must be right aligned"
        );
        assert!(
            points[0].1 < points[1].1,
            "100% and 0% must have different heights"
        );
    }

    #[test]
    fn small_screens_preserve_live_readings_and_unknown_values() {
        let mut stats = sample(1);
        stats.cpu = None;
        stats.temperature = None;
        let screen = render(32, 8, &stats, &[]).join("\n");
        for value in [
            "CPU   n/a",
            "1.0 / 4.0 GiB",
            "CPU temp",
            "Load 1/5/15m",
            "cpu0",
        ] {
            assert!(screen.contains(value), "{screen}");
        }
    }
}
