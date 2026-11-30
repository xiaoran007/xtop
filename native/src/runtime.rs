use crate::{refresh::RefreshMenu, WINDOW};
use crossterm::event::{self, Event, KeyCode, KeyEventKind, KeyModifiers};
use ratatui::Frame;
use std::io::{self, IsTerminal};
use std::time::{Duration, Instant};

pub fn run<S>(
    mock: bool,
    mut state: S,
    mut sample: impl FnMut(&mut S, Duration, bool) -> io::Result<()>,
    draw: impl Fn(&mut Frame, &S, &str),
    keypress: impl Fn(&mut S, KeyCode) -> bool,
) -> io::Result<()> {
    if !io::stdin().is_terminal() || !io::stdout().is_terminal() {
        return Err(io::Error::other(
            "the dashboard requires an interactive terminal",
        ));
    }
    let start = if mock {
        for second in 0..WINDOW.as_secs() {
            let at = Duration::from_secs(second);
            sample(&mut state, at, false)?;
        }
        WINDOW
    } else {
        Duration::ZERO
    };

    let clock = Instant::now();
    sample(&mut state, start, false)?;
    let mut terminal = ratatui::try_init()?;
    let result = (|| {
        let mut refresh = RefreshMenu::default();
        let mut next_sample = refresh.interval();
        let mut redraw = true;
        loop {
            let elapsed = clock.elapsed();
            if elapsed >= next_sample {
                let at = start + elapsed;
                next_sample += refresh.interval();
                let missed = elapsed >= next_sample;
                if missed {
                    next_sample = elapsed + refresh.interval();
                }
                sample(&mut state, at, missed)?;
                redraw = true;
            }
            if redraw {
                terminal.draw(|frame| {
                    draw(frame, &state, refresh.label());
                    refresh.draw(frame);
                })?;
                redraw = false;
            }
            if event::poll(next_sample.saturating_sub(clock.elapsed()))? {
                match event::read()? {
                    Event::Key(key) if key.kind == KeyEventKind::Press => {
                        if key.code == KeyCode::Char('q')
                            || (key.code == KeyCode::Char('c')
                                && key.modifiers.contains(KeyModifiers::CONTROL))
                        {
                            return Ok(());
                        }
                        let previous = refresh.interval();
                        redraw = refresh.handle_key(key.code)
                            || (!refresh.is_open() && keypress(&mut state, key.code));
                        if refresh.interval() != previous {
                            next_sample = clock.elapsed() + refresh.interval();
                        }
                    }
                    Event::Resize(..) => redraw = true,
                    _ => {}
                }
            }
        }
    })();
    ratatui::restore();
    result
}
