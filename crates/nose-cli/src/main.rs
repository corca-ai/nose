//! `nose` — multi-language code clone detector CLI.

use std::process::ExitCode;

/// Exits with 1 if a requested gate found something, and with 2 if nose could not do its work.
fn main() -> ExitCode {
    nose_cli::install_broken_pipe_guard();
    // rayon executes tasks both on its pool workers AND inline on the calling thread,
    // so enlarge the workers' stacks here and run the command body on a big-stack
    // thread below — otherwise a deep file lowered inline on a normal-stack thread
    // still overflows.
    let _ = rayon::ThreadPoolBuilder::new()
        .stack_size(nose_cli::STACK_SIZE)
        .build_global();
    let result = std::thread::Builder::new()
        .stack_size(nose_cli::STACK_SIZE)
        .spawn(nose_cli::run_command)
        .expect("spawn worker thread")
        .join()
        .expect("worker thread panicked");
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("Error: {error:?}");
            ExitCode::from(2)
        }
    }
}
