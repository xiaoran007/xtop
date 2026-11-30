use std::time::{SystemTime, UNIX_EPOCH};

use ratatui::{
    layout::{Constraint, Layout, Margin, Rect},
    style::{Color, Modifier, Style},
    symbols::Marker,
    text::{Line, Span},
    widgets::{Axis, Block, Chart, Dataset, GraphType, LineGauge, Paragraph},
    Frame,
};

use crate::{
    collector::Snapshot,
    history::{History, Metric, WINDOW},
};

const BORDER: Color = Color::Rgb(79, 143, 104);
const TEXT: Color = Color::Rgb(215, 215, 215);
const MUTED: Color = Color::Rgb(161, 170, 163);
const CPU: Color = Color::Rgb(56, 216, 232);
const MEMORY: Color = Color::Rgb(216, 196, 90);
const TEMPERATURE: Color = Color::Rgb(120, 217, 139);

fn bold(color: Color) -> Style {
    Style::default().fg(color).add_modifier(Modifier::BOLD)
}

fn percent(value: Option<f64>) -> String {
    value.map_or_else(|| "n/a".into(), |v| format!("{v:.0}%"))
}

fn memory(value: Option<u64>, total: Option<u64>) -> String {
    value.map_or_else(
        || "n/a".into(),
        |v| {
            if total.is_some_and(|t| t >= 1024 * 1024) {
                format!("{:.2} GiB", v as f64 / (1024.0 * 1024.0))
            } else {
                format!("{:.0} MiB", v as f64 / 1024.0)
            }
        },
    )
}

fn temp(value: Option<f64>) -> String {
    value.map_or_else(|| "n/a".into(), |v| format!("{v:.1}°C"))
}

fn panel(frame: &mut Frame, area: Rect, title: &str) -> Rect {
    let block = Block::bordered()
        .border_style(BORDER)
        .title(Span::styled(format!(" {title} "), bold(TEXT)));
    let content = block.inner(area);
    frame.render_widget(block, area);
    content
}

fn split_x(area: Rect, left: u16) -> (Rect, Rect) {
    let width = left.min(area.width);
    (
        Rect::new(area.x, area.y, width, area.height),
        Rect::new(area.x + width, area.y, area.width - width, area.height),
    )
}

fn split_y(area: Rect, top: u16) -> (Rect, Rect) {
    let height = top.min(area.height);
    (
        Rect::new(area.x, area.y, area.width, height),
        Rect::new(area.x, area.y + height, area.width, area.height - height),
    )
}

// Keep the value visible even when a narrow terminal truncates the label.
fn pair(frame: &mut Frame, area: Rect, label: &str, value: &str, color: Color) {
    let right = Line::styled(value, color);
    let (left, right_area) = split_x(area, area.width.saturating_sub(right.width() as u16));
    frame.render_widget(Line::styled(label, TEXT), left);
    frame.render_widget(right.right_aligned(), right_area);
}

fn clock() -> String {
    let seconds = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
        % 86_400;
    format!(
        "{:02}:{:02}:{:02} UTC",
        seconds / 3600,
        seconds / 60 % 60,
        seconds % 60
    )
}

pub fn draw(
    frame: &mut Frame,
    sample: &Snapshot,
    history: &History,
    interval_label: &str,
    mock: bool,
) {
    let screen = frame.area();
    frame.render_widget(
        Block::new().style(Style::default().bg(Color::Black).fg(TEXT)),
        screen,
    );
    let [header, body, footer] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Fill(1),
        Constraint::Length(1),
    ])
    .areas(screen);

    let keys = if screen.width >= 64 {
        format!("{}   [r] Refresh  [q] Quit ", clock())
    } else {
        "[r] Refresh  [q] Quit".to_owned()
    };
    let (model, actions) = split_x(header, header.width.saturating_sub(keys.len() as u16));
    frame.render_widget(
        Line::from(vec![
            Span::styled(" xtop  ", bold(CPU)),
            Span::styled(&*sample.model, bold(TEXT)),
        ]),
        model,
    );
    frame.render_widget(Line::from(keys), actions);
    let source = if mock { "Simulated" } else { "Live" };
    let status = if footer.width >= 48 {
        format!("  {source}  |  {interval_label} refresh  |  60s history")
    } else {
        format!("  {interval_label} refresh  |  {source}")
    };
    frame.render_widget(
        Line::from(vec![
            Span::styled("STATUS", bold(TEMPERATURE)),
            Span::styled(status, MUTED),
        ]),
        footer,
    );

    let count = sample.cores.len();
    let columns = usize::from((body.width.saturating_sub(2) / 16).max(1)).min(count.max(1));
    let rows = count.div_ceil(columns);
    let show_summary = body.width >= 100 && usize::from(body.width - 2) / columns >= 23;
    let card_height = if show_summary { 5 } else { 4 };
    let overview_height = 2 + rows * card_height;
    if body.width < 74 || usize::from(body.height) < overview_height + 14 {
        compact(frame, body, sample, history);
        return;
    }

    let (overview, lower) = split_y(body, overview_height as u16);
    let inside = panel(frame, overview, "OVERVIEW  CPU cores");
    for (index, (name, busy)) in sample.cores.iter().enumerate() {
        let col = index % columns;
        let start = usize::from(inside.width) * col / columns;
        let end = usize::from(inside.width) * (col + 1) / columns;
        let area = Rect::new(
            inside.x + start as u16,
            inside.y + (index / columns * card_height) as u16,
            (end - start) as u16,
            card_height as u16,
        );
        let inner = panel(frame, area, name).inner(Margin::new(1, 0));
        let mut lines = inner.rows();
        pair(frame, lines.next().unwrap(), "Busy", &percent(*busy), CPU);
        spark(
            frame,
            lines.next().unwrap(),
            &history.series(Metric::Core(name)),
            100.0,
            CPU,
        );
        if let Some(row) = lines.next() {
            let (avg, peak) = history.core_summary(name);
            pair(
                frame,
                row,
                &format!("avg {}", percent(avg)),
                &format!("peak {}", percent(peak)),
                MUTED,
            );
        }
    }

    let split = if body.width >= 100 { 64 } else { 60 };
    let (history_box, detail_box) = split_x(lower, (u32::from(lower.width) * split / 100) as u16);
    let charts = panel(frame, history_box, "HISTORY  60s").inner(Margin::new(1, 0));
    draw_history(frame, charts, sample, history);
    let details = panel(frame, detail_box, "BOARD DETAIL").inner(Margin::new(1, 0));
    draw_details(frame, details, sample, history);
}

fn compact(frame: &mut Frame, area: Rect, sample: &Snapshot, history: &History) {
    let total = sample.memory.map(|(_, t)| t);
    let load = sample
        .load
        .map_or_else(|| "n/a".into(), |[a, b, c]| format!("{a:.2} {b:.2} {c:.2}"));
    let mut lines = vec![
        Line::styled(format!("CPU   {}", percent(sample.cpu)), bold(CPU)),
        Line::styled(
            format!(
                "Memory   {} / {}",
                memory(sample.memory.map(|(v, _)| v), total),
                memory(total, total)
            ),
            MEMORY,
        ),
        Line::styled(
            format!("CPU temp   {}", temp(sample.temperature)),
            TEMPERATURE,
        ),
        Line::from(format!("Load 1/5/15m   {load}")),
    ];
    for (name, usage) in &sample.cores {
        lines.push(Line::from(format!("{name:<7}{}", percent(*usage))));
    }
    let (readings, chart) = split_y(area, lines.len().min(usize::from(area.height)) as u16);
    frame.render_widget(Paragraph::new(lines), readings);
    if chart.width >= 32 && chart.height >= 5 {
        let inner = panel(frame, chart, "CPU history  60s");
        plot_history(
            frame,
            inner,
            &history.series(Metric::Cpu),
            100.,
            "100%",
            "0%",
            CPU,
        );
    }
}

// Map the 60 seconds to the available cells. Multiple readings in one cell retain
// the peak; interpolation between adjacent valid readings keeps slower cadences legible.
fn spark(frame: &mut Frame, area: Rect, series: &[(f64, Option<f64>)], max: f64, color: Color) {
    let width = usize::from(area.width);
    if width == 0 {
        return;
    }
    let mut bins: Vec<Option<f64>> = vec![None; width];
    let mut previous: Option<(usize, f64)> = None;
    for &(time, value) in series {
        let Some(v) = value else {
            previous = None;
            continue;
        };
        let column = ((time / WINDOW.as_secs_f64() + 1.).clamp(0., 1.) * (width - 1) as f64).round()
            as usize;
        if let Some((old, old_value)) = previous {
            for (i, bin) in bins.iter_mut().enumerate().take(column).skip(old + 1) {
                *bin = Some(old_value + (v - old_value) * (i - old) as f64 / (column - old) as f64);
            }
        }
        bins[column] = Some(bins[column].map_or(v, |a| a.max(v)));
        previous = Some((column, v));
    }
    const BARS: [char; 8] = ['▁', '▂', '▃', '▄', '▅', '▆', '▇', '█'];
    let text: String = bins
        .into_iter()
        .map(|v| {
            v.map_or(' ', |v| {
                BARS[((v / max).clamp(0., 1.) * 7.).round() as usize]
            })
        })
        .collect();
    frame.render_widget(Line::styled(text, color), area);
}

fn draw_history(frame: &mut Frame, area: Rect, sample: &Snapshot, history: &History) {
    let (graphs, axis) = split_y(area, area.height.saturating_sub(1));
    let (cpu, ram) = split_y(graphs, graphs.height.div_ceil(2));
    let (title, plot) = split_y(cpu, 1);
    pair(frame, title, "CPU utilization", &percent(sample.cpu), CPU);
    plot_history(
        frame,
        plot,
        &history.series(Metric::Cpu),
        100.,
        "100%",
        "0%",
        CPU,
    );

    let total = sample.memory.map(|(_, t)| t);
    let used = sample.memory.map(|(v, _)| v);
    let (title, plot) = split_y(ram, 1);
    pair(frame, title, "Memory used", &memory(used, total), MEMORY);
    if let Some(total) = history.memory_capacity().filter(|t| *t > 0) {
        // Both plots use the same left margin and time axis.
        let top = if total >= 1024 * 1024 {
            format!("{:.1}G", total as f64 / (1024. * 1024.))
        } else {
            format!("{:.0}M", total as f64 / 1024.)
        };
        plot_history(
            frame,
            plot,
            &history.series(Metric::Memory),
            total as f64,
            &top,
            "0",
            MEMORY,
        );
    }
    let (_, time_axis) = split_x(axis, 5);
    pair(frame, time_axis, "-60s", "now", MUTED);
}

fn plot_history(
    frame: &mut Frame,
    area: Rect,
    series: &[(f64, Option<f64>)],
    max: f64,
    top: &str,
    bottom: &str,
    color: Color,
) {
    let (scale, plot) = split_x(area, 5);
    frame.render_widget(Line::styled(top, MUTED), scale);
    frame.render_widget(
        Line::styled(bottom, MUTED),
        scale.rows().next_back().unwrap_or_default(),
    );
    let runs: Vec<Vec<(f64, f64)>> = series
        .split(|(_, v)| v.is_none())
        .filter(|run| !run.is_empty())
        .map(|run| run.iter().filter_map(|(x, v)| v.map(|y| (*x, y))).collect())
        .collect();
    let datasets = runs
        .iter()
        .map(|run| {
            Dataset::default()
                .data(run)
                .marker(Marker::Braille)
                .style(color)
                .graph_type(if run.len() == 1 {
                    GraphType::Scatter
                } else {
                    GraphType::Line
                })
        })
        .collect();
    frame.render_widget(
        Chart::new(datasets)
            .x_axis(Axis::default().bounds([-WINDOW.as_secs_f64(), 0.]))
            .y_axis(Axis::default().bounds([0., max])),
        plot,
    );
}

fn draw_details(frame: &mut Frame, area: Rect, sample: &Snapshot, history: &History) {
    let [temp_rows, load_rows, ram_rows] =
        Layout::vertical([Constraint::Min(2), Constraint::Min(4), Constraint::Min(5)]).areas(area);
    let mut rows = temp_rows.rows();
    pair(
        frame,
        rows.next().unwrap(),
        "CPU temperature",
        &temp(sample.temperature),
        TEMPERATURE,
    );
    spark(
        frame,
        rows.next().unwrap(),
        &history.series(Metric::Temperature),
        100.,
        TEMPERATURE,
    );

    let mut rows = load_rows.rows();
    frame.render_widget(
        Line::styled("Load average", bold(TEXT)),
        rows.next().unwrap(),
    );
    for (index, label) in ["1 min", "5 min", "15 min"].into_iter().enumerate() {
        let value = sample
            .load
            .map_or_else(|| "n/a".into(), |load| format!("{:.2}", load[index]));
        pair(frame, rows.next().unwrap(), label, &value, TEXT);
    }

    let mut rows = ram_rows.rows();
    frame.render_widget(Line::styled("Memory", bold(TEXT)), rows.next().unwrap());
    let total = sample.memory.map(|(_, t)| t);
    let available = sample.memory.map(|(used, total)| total - used);
    let used = sample
        .memory
        .and_then(|(used, total)| (total > 0).then(|| 100. * used as f64 / total as f64));
    pair(
        frame,
        rows.next().unwrap(),
        "Capacity",
        &memory(total, total),
        TEXT,
    );
    pair(
        frame,
        rows.next().unwrap(),
        "Available",
        &memory(available, total),
        TEXT,
    );
    pair(frame, rows.next().unwrap(), "Used", &percent(used), MEMORY);
    if let Some(used) = used {
        frame.render_widget(
            LineGauge::default()
                .ratio((used / 100.).clamp(0., 1.))
                .label("")
                .filled_style(MEMORY)
                .unfilled_style(BORDER),
            rows.next().unwrap(),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::{backend::TestBackend, Terminal};
    use std::time::Duration;

    fn sample(core_count: usize) -> Snapshot {
        Snapshot {
            model: "Raspberry Pi 5".into(),
            cpu: Some(25.0),
            cores: (0..core_count)
                .map(|i| (format!("cpu{i}"), Some(25.0)))
                .collect(),
            memory: Some((1024 * 1024, 4 * 1024 * 1024)),
            load: Some([0.5, 1.0, 1.2]),
            temperature: Some(42.5),
        }
    }

    fn render(width: u16, height: u16, draw: impl FnOnce(&mut Frame)) -> Vec<String> {
        let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
        terminal.draw(draw).unwrap();
        let buf = terminal.backend().buffer();
        (0..height)
            .map(|y| (0..width).map(|x| buf[(x, y)].symbol()).collect())
            .collect()
    }

    #[test]
    fn classic_overview_fits_ssh_and_widescreen() {
        for (w, h, wide) in [(80, 24, false), (120, 30, true)] {
            let mut history = History::default();
            history.record(Duration::ZERO, sample(4), false);
            let rows = render(w, h, |f| draw(f, history.latest(), &history, "2s", true));
            assert!(rows[0].contains("[r] Refresh") && rows[0].contains("[q] Quit"));
            assert!(rows[1].contains("OVERVIEW"));
            for i in 0..4 {
                assert!(rows[2].contains(&format!("cpu{i}")));
            }
            assert_eq!(rows[5].contains("peak 25%"), wide);
            let split_row = if wide { 8 } else { 7 };
            assert!(
                rows[split_row].contains("HISTORY  60s")
                    && rows[split_row].contains("BOARD DETAIL")
            );
            let screen = rows.join("\n");
            for value in [
                "CPU utilization",
                "Memory used",
                "1.00 GiB",
                "CPU temperature",
                "42.5°C",
                "Load average",
                "1 min",
                "5 min",
                "15 min",
                "Capacity",
                "4.00 GiB",
                "Available",
                "3.00 GiB",
                "Used",
                "-60s",
                "now",
            ] {
                assert!(screen.contains(value), "missing {value}\n{screen}");
            }
            let footer = rows.last().unwrap();
            assert!(
                footer.contains("Simulated")
                    && footer.contains("2s refresh")
                    && footer.contains("60s history")
            );
        }
    }

    #[test]
    fn compact_shows_unknown_values_and_discoverable_controls() {
        let mut sample = sample(1);
        sample.cpu = None;
        sample.temperature = None;
        let mut history = History::default();
        history.record(Duration::ZERO, sample, false);
        let rows = render(32, 9, |f| {
            draw(f, history.latest(), &history, "0.5s", false)
        });
        let screen = rows.join("\n");
        for value in [
            "CPU   n/a",
            "CPU temp   n/a",
            "cpu0",
            "0.5s refresh",
            "[r] Refresh",
        ] {
            assert!(screen.contains(value), "{screen}");
        }
    }

    #[test]
    fn low_height_preserves_cpu_history_when_there_is_room() {
        let mut history = History::default();
        history.record(Duration::ZERO, sample(4), false);
        let rows = render(48, 18, |f| draw(f, history.latest(), &history, "1s", false));
        assert!(rows.iter().any(|row| row.contains("CPU history")));
        assert!(rows.iter().any(|row| row.contains("cpu3")));
    }

    #[test]
    fn missing_memory_reading_leaves_previous_observations_visible() {
        let mut history = History::default();
        history.record(Duration::ZERO, sample(4), false);
        let mut missing = sample(4);
        missing.memory = None;
        history.record(Duration::from_secs(4), missing, false);
        let rows = render(80, 24, |f| draw(f, history.latest(), &history, "1s", false));
        let memory_row = rows
            .iter()
            .position(|row| row.contains("Memory used"))
            .unwrap();
        assert!(rows[memory_row]
            .chars()
            .take(48)
            .collect::<String>()
            .contains("n/a"));
        assert!(rows[memory_row + 1].contains("4.0G"));
        assert!(rows[memory_row + 2..rows.len() - 3].iter().any(|row| {
            row.chars()
                .take(48)
                .any(|c| ('\u{2801}'..='\u{28ff}').contains(&c))
        }));
    }

    #[test]
    fn sparse_samples_use_elapsed_time_in_both_plots_and_sparklines() {
        let points = [
            (-60.0, Some(0.0)),
            (-40.0, None),
            (-3.0, Some(100.0)),
            (0.0, Some(100.0)),
        ];
        let rows = render(66, 8, |frame| {
            plot_history(
                frame,
                Rect::new(0, 0, 66, 7),
                &points,
                100.,
                "100%",
                "0%",
                CPU,
            );
            spark(frame, Rect::new(5, 7, 61, 1), &points, 100., CPU);
        });
        assert_eq!(rows[7].trim_end(), format!("     ▁{}████", " ".repeat(56)));
        let is_braille = |c: char| ('\u{2801}'..='\u{28ff}').contains(&c);
        let plotted: Vec<_> = rows[..7]
            .iter()
            .enumerate()
            .flat_map(|(y, row)| {
                row.chars()
                    .enumerate()
                    .filter(move |(_, c)| is_braille(*c))
                    .map(move |(x, _)| (x, y))
            })
            .collect();
        assert!(plotted.iter().any(|&(x, y)| x == 5 && y == 6), "{rows:?}");
        assert!(plotted.iter().any(|&(x, y)| x > 60 && y == 0), "{rows:?}");
        assert!(!plotted.iter().any(|&(x, _)| (8..60).contains(&x)));
    }
}
