use ratatui::{
    layout::{Constraint, Margin, Rect},
    style::Style,
    text::{Line, Span},
    widgets::{Cell, Paragraph, Row, Table, Wrap},
    Frame,
};

use super::super::Process;
use super::{gib, Gpu, MUTED, NA, SELECTED, TEXT, VRAM};
use crate::widgets::{bold, panel, split_y};

fn command(p: &Process) -> &str {
    if !p.command.is_empty() {
        &p.command
    } else if !p.name.is_empty() {
        &p.name
    } else {
        NA
    }
}

fn allocation_column(gpu: &Gpu) -> Option<&'static str> {
    match &gpu.jetson {
        // Device FDs identify clients but carry no allocation size.
        Some(board) if board.sysfs => None,
        Some(_) => Some("GPU alloc"),
        None => Some("VRAM"),
    }
}

pub(super) fn overview(frame: &mut Frame, area: Rect, gpu: &Gpu) {
    table(frame, area, gpu, None);
}

pub(super) fn page(frame: &mut Frame, area: Rect, gpu: &Gpu, scroll: usize) {
    let rows = gpu.processes.as_deref().unwrap_or_default();
    let cursor = scroll.min(rows.len().saturating_sub(1));
    if rows.is_empty() {
        table(frame, area, gpu, None);
        return;
    }
    let table_height = (rows.len().min(usize::from(area.height / 2)) as u16 + 3)
        .min(area.height.saturating_sub(5).max(4));
    let (processes, detail) = split_y(area, table_height);
    table(frame, processes, gpu, Some(cursor));
    let p = &rows[cursor];
    let inner = panel(frame, detail, &format!("COMMAND DETAILS  /  PID {}", p.pid))
        .inner(Margin::new(1, 0));
    let (title, body) = split_y(inner, 1);
    let attributes = if allocation_column(gpu).is_some() {
        format!("   {}   {}", p.kind, gib(p.memory))
    } else {
        format!("   {}", p.kind)
    };
    frame.render_widget(
        Line::from(vec![
            Span::styled(p.name.as_str(), bold(SELECTED)),
            Span::styled(attributes, MUTED),
        ]),
        title,
    );
    frame.render_widget(Paragraph::new(command(p)).wrap(Wrap { trim: false }), body);
}

fn table(frame: &mut Frame, area: Rect, gpu: &Gpu, cursor: Option<usize>) {
    let visible = usize::from(area.height.saturating_sub(3));
    let count = gpu.processes.as_ref().map_or(0, Vec::len);
    let start = cursor.map_or(0, |n| n.saturating_sub(visible.saturating_sub(1)));
    let more = if count > visible {
        format!(
            "  ·  {}–{} of {count}{}",
            start + 1,
            (start + visible).min(count),
            if cursor.is_none() { "  [p] all" } else { "" }
        )
    } else {
        String::new()
    };
    let inner = panel(
        frame,
        area,
        &format!("MY PROCESSES  /  GPU {}{more}", gpu.index),
    )
    .inner(Margin::new(1, 0));
    let Some(rows) = &gpu.processes else {
        frame.render_widget(
            Line::styled("Process information unavailable", MUTED),
            inner,
        );
        return;
    };
    if rows.is_empty() {
        frame.render_widget(
            Line::styled("No visible processes for the current user", MUTED),
            inner,
        );
        return;
    }
    let show_type = inner.width >= 94;
    let show_gpu = inner.width >= 48;
    let mut headers = Vec::new();
    let mut widths = Vec::new();
    if show_gpu {
        headers.push(Cell::from("GPU"));
        widths.push(Constraint::Length(4));
    }
    headers.push(Cell::from("PID"));
    widths.push(Constraint::Length(8));
    if show_type {
        headers.push(Cell::from("TYPE"));
        widths.push(Constraint::Length(10));
    }
    headers.push(Cell::from("COMMAND"));
    widths.push(Constraint::Fill(1));
    let allocation = allocation_column(gpu);
    if let Some(label) = allocation {
        headers.push(Cell::from(Line::from(label).right_aligned()));
        widths.push(Constraint::Length(9));
    }

    let entries = rows
        .iter()
        .enumerate()
        .skip(start)
        .take(visible)
        .map(|(i, p)| {
            let selected = cursor == Some(i);
            let mut cells = Vec::new();
            if show_gpu {
                cells.push(Cell::from(format!(
                    "{}{}",
                    if selected { "▸" } else { " " },
                    gpu.index
                )));
            }
            cells.push(Cell::from(p.pid.to_string()));
            if show_type {
                cells.push(Cell::from(p.kind.as_str()));
            }
            cells.push(Cell::from(command(p)));
            if allocation.is_some() {
                cells.push(Cell::from(
                    Line::styled(gib(p.memory), VRAM).right_aligned(),
                ));
            }
            Row::new(cells).style(if selected {
                bold(SELECTED)
            } else {
                Style::default().fg(TEXT)
            })
        });
    frame.render_widget(
        Table::new(entries, widths)
            .column_spacing(2)
            .header(Row::new(headers).style(MUTED)),
        inner,
    );
}
