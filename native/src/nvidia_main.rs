mod gpu;
use xtop_rpi::widgets;

use gpu::{Gpu, State};
use std::{env, io, process::ExitCode, time::Duration};

fn monitor(mock: bool, mut sample: impl FnMut(Duration) -> io::Result<Vec<Gpu>>) -> io::Result<()> {
    xtop_rpi::runtime::run(
        mock,
        State::default(),
        |state, at, missed| state.record(at, sample(at)?, missed),
        |frame, state, interval| gpu::ui::draw(frame, state, interval, mock),
        State::keypress,
    )
}

#[cfg(any(target_os = "linux", target_os = "windows"))]
fn live() -> io::Result<()> {
    let mut nvml = gpu::nvml::Collector::new()?;
    monitor(false, |_| nvml.sample())
}

#[cfg(not(any(target_os = "linux", target_os = "windows")))]
fn live() -> io::Result<()> {
    Err(io::Error::other(
        "live NVIDIA monitoring requires Linux or Windows; use xtop --mock-gpu to preview",
    ))
}

fn main() -> ExitCode {
    let args: Vec<_> = env::args_os().skip(1).collect();
    let result = match args.as_slice() {
        [] => live(),
        [arg] if arg == "--mock" => monitor(true, |at| Ok(gpu::mock::sample(at))),
        [arg] if arg == "-h" || arg == "--help" => {
            println!("Usage: xtop-nvidia [--mock]\n\nNVIDIA classic overview. Press r for the refresh interval or q to quit.");
            return ExitCode::SUCCESS;
        }
        _ => {
            eprintln!("Usage: xtop-nvidia [--mock]");
            return ExitCode::from(2);
        }
    };
    if let Err(error) = result {
        eprintln!("xtop-nvidia: {error}");
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    }
}
