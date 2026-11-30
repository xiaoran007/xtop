mod collector;
mod mock;
mod ui;

use std::collections::VecDeque;
use std::env;
use std::io::{self, IsTerminal};
use std::process::ExitCode;
use std::time::{Duration, Instant};

use crossterm::event::{self, Event, KeyCode, KeyEventKind, KeyModifiers};

use collector::{Collector, Snapshot};

const SAMPLE_INTERVAL: Duration = Duration::from_secs(1);

fn record_sample(history: &mut VecDeque<Option<f64>>, cpu: Option<f64>, missed: u64) {
    // A delayed sample leaves a gap on the time axis, e.g. after system suspend.
    let gaps = missed.min((ui::HISTORY_SAMPLES - 1) as u64) as usize;
    let keep = ui::HISTORY_SAMPLES - 1 - gaps;
    history.drain(..history.len().saturating_sub(keep));
    history.extend(std::iter::repeat_n(None, gaps));
    history.push_back(cpu);
}

fn monitor(
    mut history: VecDeque<Option<f64>>,
    mut sample: impl FnMut() -> io::Result<Snapshot>,
) -> io::Result<()> {
    if !io::stdin().is_terminal() || !io::stdout().is_terminal() {
        return Err(io::Error::other(
            "the dashboard requires an interactive terminal",
        ));
    }
    let mut snapshot = sample()?;
    history.push_back(snapshot.cpu);
    let mut terminal = ratatui::try_init()?;
    let result = (|| {
        let mut next_sample = Instant::now() + SAMPLE_INTERVAL;
        let mut redraw = true;
        loop {
            if Instant::now() >= next_sample {
                snapshot = sample()?;
                let missed = next_sample.elapsed().as_secs();
                record_sample(&mut history, snapshot.cpu, missed);
                next_sample += Duration::from_secs(missed + 1);
                redraw = true;
            }
            if redraw {
                terminal.draw(|frame| ui::draw(frame, &snapshot, &history))?;
                redraw = false;
            }
            if event::poll(next_sample.saturating_duration_since(Instant::now()))? {
                match event::read()? {
                    Event::Key(key) if key.kind == KeyEventKind::Press => {
                        if key.code == KeyCode::Char('q')
                            || (key.code == KeyCode::Char('c')
                                && key.modifiers.contains(KeyModifiers::CONTROL))
                        {
                            return Ok(());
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
        [] => Collector::new()
            .and_then(|mut collector| monitor(VecDeque::new(), || collector.sample())),
        [flag] if flag == "--mock" => {
            let mut mock = mock::MockPi::default();
            let history = (1..ui::HISTORY_SAMPLES)
                .map(|_| mock.sample().cpu)
                .collect();
            monitor(history, || Ok(mock.sample()))
        }
        [flag] if flag == "--help" || flag == "-h" => {
            println!("Usage: xtop-rpi [--mock]\n\nDisplay the Raspberry Pi CPU dashboard. Press q to quit.");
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn late_samples_leave_gaps_in_the_visible_window() {
        let mut history = VecDeque::from([Some(15.0)]);
        record_sample(&mut history, Some(20.0), 2);
        assert_eq!(history, [Some(15.0), None, None, Some(20.0)]);
        record_sample(&mut history, Some(75.0), 120);
        assert_eq!(history.len(), ui::HISTORY_SAMPLES);
        assert_eq!(
            history.iter().flatten().copied().collect::<Vec<_>>(),
            [75.0]
        );
    }
}
