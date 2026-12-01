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
    #[cfg(target_os = "linux")]
    let backend = gpu::jetson::backend(std::path::Path::new("/"));
    #[cfg(target_os = "linux")]
    if matches!(backend, Some(gpu::jetson::Backend::Sysfs)) {
        let mut board = gpu::jetson::Collector::new()?;
        return monitor(false, |_| board.sample());
    }
    let mut nvml = gpu::nvml::Collector::new()?;
    #[cfg(target_os = "linux")]
    if matches!(backend, Some(gpu::jetson::Backend::Nvml)) {
        nvml.identify_jetson(
            gpu::jetson::l4t_version(std::path::Path::new("/")).as_deref(),
            gpu::jetson::power_mode().as_deref(),
        )?;
    }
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
        [arg] if arg == "--mock-jetson" => monitor(true, |at| Ok(gpu::mock::jetson(at))),
        [arg] if arg == "-h" || arg == "--help" => {
            println!("Usage: xtop-nvidia [--mock | --mock-jetson]\n\nNVIDIA and Jetson classic overview. Press r for the refresh interval or q to quit.");
            return ExitCode::SUCCESS;
        }
        _ => {
            eprintln!("Usage: xtop-nvidia [--mock | --mock-jetson]");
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
