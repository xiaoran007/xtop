use std::time::{SystemTime, UNIX_EPOCH};

use crate::WINDOW;
use ratatui::{
    layout::Rect,
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::Block,
    Frame,
};

pub const BORDER: Color = Color::Rgb(79, 143, 104);
pub const TEXT: Color = Color::Rgb(215, 215, 215);
pub fn bold(color: Color) -> Style {
    Style::default().fg(color).add_modifier(Modifier::BOLD)
}

pub fn panel(frame: &mut Frame, area: Rect, title: &str) -> Rect {
    let block = Block::bordered()
        .border_style(BORDER)
        .title(Span::styled(format!(" {title} "), bold(TEXT)));
    let content = block.inner(area);
    frame.render_widget(block, area);
    content
}

pub fn split_x(area: Rect, left: u16) -> (Rect, Rect) {
    let width = left.min(area.width);
    (
        Rect::new(area.x, area.y, width, area.height),
        Rect::new(area.x + width, area.y, area.width - width, area.height),
    )
}

pub fn split_y(area: Rect, top: u16) -> (Rect, Rect) {
    let height = top.min(area.height);
    (
        Rect::new(area.x, area.y, area.width, height),
        Rect::new(area.x, area.y + height, area.width, area.height - height),
    )
}

// Keep the value visible even when a narrow terminal truncates the label.
pub fn pair(frame: &mut Frame, area: Rect, label: &str, value: &str, color: Color) {
    let right = Line::styled(value, color);
    let (left, right_area) = split_x(area, area.width.saturating_sub(right.width() as u16));
    frame.render_widget(Line::styled(label, TEXT), left);
    frame.render_widget(right.right_aligned(), right_area);
}

pub fn clock() -> String {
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

// Map the 60 seconds to the available cells. Multiple readings in one cell retain
// the peak; interpolation between adjacent valid readings keeps slower cadences legible.
pub fn spark_bins(series: &[(f64, Option<f64>)], width: usize) -> Vec<Option<f64>> {
    if width == 0 {
        return Vec::new();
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
    bins
}

pub fn spark(frame: &mut Frame, area: Rect, series: &[(f64, Option<f64>)], max: f64, color: Color) {
    let bins = spark_bins(series, usize::from(area.width));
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
