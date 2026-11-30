mod collector;
mod history;
mod mock;
mod refresh;
mod ui;

use std::env;
use std::io::{self, IsTerminal};
use std::process::ExitCode;
use std::time::{Duration, Instant};

use crossterm::event::{self, Event, KeyCode, KeyEventKind, KeyModifiers};

use collector::{Collector, Snapshot};
use history::{History, WINDOW};
use refresh::RefreshMenu;

fn monitor(mock: bool, mut sample: impl FnMut(Duration) -> io::Result<Snapshot>) -> io::Result<()> {
    if !io::stdin().is_terminal() || !io::stdout().is_terminal() {
        return Err(io::Error::other(
            "the dashboard requires an interactive terminal",
        ));
    }
    let mut history = History::default();
    let start = if mock {
        for second in 0..WINDOW.as_secs() {
            let at = Duration::from_secs(second);
            history.record(at, sample(at)?, false);
        }
        WINDOW
    } else {
        Duration::ZERO
    };

    let clock = Instant::now();
    history.record(start, sample(start)?, false);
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
                history.record(at, sample(at)?, missed);
                redraw = true;
            }
            if redraw {
                terminal.draw(|frame| {
                    ui::draw(frame, history.latest(), &history, refresh.label(), mock);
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
                        redraw = refresh.handle_key(key.code);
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

fn main() -> ExitCode {
    let args: Vec<_> = env::args_os().skip(1).collect();
    let result = match args.as_slice() {
        [] => Collector::new().and_then(|mut collector| monitor(false, |_| collector.sample())),
        [flag] if flag == "--mock" => monitor(true, |at| Ok(mock::sample(at))),
        [flag] if flag == "--help" || flag == "-h" => {
            println!("Usage: xtop-rpi [--mock]\n\nDisplay the Raspberry Pi CPU dashboard. Press r to set the refresh interval or q to quit.");
            return ExitCode::SUCCESS;
        }
        _ => {
            eprintln!("Usage: xtop-rpi [--mock]");
            return ExitCode::from(2);
        }
    };
    if let Err(error) = result {
        eprintln!("xtop-rpi: {error}");
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}
