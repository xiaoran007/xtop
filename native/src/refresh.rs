use std::time::Duration;

use crossterm::event::KeyCode;
use ratatui::{
    layout::Constraint,
    style::{Color, Style},
    text::Line,
    widgets::{Block, Clear, Paragraph},
    Frame,
};

const OPTIONS: [(&str, Duration); 4] = [
    ("0.5s", Duration::from_millis(500)),
    ("1s", Duration::from_secs(1)),
    ("2s", Duration::from_secs(2)),
    ("5s", Duration::from_secs(5)),
];

pub struct RefreshMenu {
    active: usize,
    cursor: Option<usize>,
}

impl Default for RefreshMenu {
    fn default() -> Self {
        Self {
            active: 1,
            cursor: None,
        }
    }
}

impl RefreshMenu {
    pub fn is_open(&self) -> bool {
        self.cursor.is_some()
    }

    pub fn interval(&self) -> Duration {
        OPTIONS[self.active].1
    }

    pub fn label(&self) -> &str {
        OPTIONS[self.active].0
    }

    pub fn handle_key(&mut self, key: KeyCode) -> bool {
        self.cursor = match (self.cursor, key) {
            (None, KeyCode::Char('r')) => Some(self.active),
            (Some(i), KeyCode::Up) => Some(i.saturating_sub(1)),
            (Some(i), KeyCode::Down) => Some((i + 1).min(OPTIONS.len() - 1)),
            (Some(i), KeyCode::Enter) => {
                self.active = i;
                None
            }
            (Some(_), KeyCode::Esc | KeyCode::Char('r')) => None,
            _ => return false,
        };
        true
    }

    pub fn draw(&self, frame: &mut Frame) {
        let Some(cursor) = self.cursor else { return };
        let area = frame
            .area()
            .centered(Constraint::Max(36), Constraint::Max(8));
        frame.render_widget(Clear, area);
        if area.height < 7 || area.width < 22 {
            let lines = vec![
                Line::from(format!("↑ {} ↓", OPTIONS[cursor].0)),
                Line::from("Enter apply  Esc cancel"),
            ];
            frame.render_widget(Paragraph::new(lines), area);
            return;
        }
        let selection = Style::default().fg(Color::Black).bg(Color::Cyan);
        let mut lines: Vec<_> = OPTIONS
            .iter()
            .enumerate()
            .map(|(i, (label, _))| {
                let marker = if i == cursor { "›" } else { " " };
                let active = if i == self.active { "  current" } else { "" };
                let line = Line::from(format!(" {marker} {label:<5}{active}"));
                if i == cursor {
                    line.style(selection)
                } else {
                    line
                }
            })
            .collect();
        lines.push(Line::from(if area.width >= 35 {
            " ↑↓ move  Enter apply  Esc cancel"
        } else {
            " ↑↓  Enter OK  Esc"
        }));
        let panel = Block::bordered().title(" Refresh interval ");
        frame.render_widget(Paragraph::new(lines).block(panel), area);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn navigating_and_cancelling_keeps_the_active_interval() {
        let mut menu = RefreshMenu::default();
        assert!(!menu.handle_key(KeyCode::Up));
        menu.handle_key(KeyCode::Char('r'));
        menu.handle_key(KeyCode::Down);
        menu.handle_key(KeyCode::Esc);
        assert_eq!(menu.interval(), Duration::from_secs(1));
        menu.handle_key(KeyCode::Char('r'));
        menu.handle_key(KeyCode::Up);
        menu.handle_key(KeyCode::Enter);
        assert_eq!(menu.interval(), Duration::from_millis(500));
        assert_eq!(menu.cursor, None);
        assert_eq!(menu.label(), "0.5s");
    }
}
