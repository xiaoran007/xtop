mod collector;
mod history;
mod mock;
mod ui;

use collector::{Collector, Snapshot};
use history::History;
use std::{env, io, process::ExitCode, time::Duration};

fn monitor(mock: bool, mut sample: impl FnMut(Duration) -> io::Result<Snapshot>) -> io::Result<()> {
    xtop_rpi::runtime::run(
        mock,
        History::default(),
        |history, at, missed| {
            history.record(at, sample(at)?, missed);
            Ok(())
        },
        |frame, history, interval| ui::draw(frame, history.latest(), history, interval, mock),
        |_, _| false,
    )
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
