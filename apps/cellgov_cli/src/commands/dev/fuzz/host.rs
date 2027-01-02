//! The host settings and the stdout write that the `dev fuzz` verbs share.

use std::time::Duration;

use super::error::FuzzCliError;

/// The campaign runner's worker bound, which the scans and the census
/// share.
const MAX_HOST_WORKERS: usize = cellgov_fuzz::runner::MAX_CAMPAIGN_WORKERS;

pub(super) const fn reports_progress(requested: bool, quiet: bool) -> bool {
    requested && !quiet
}

/// The requested worker count, or this host's parallelism up to
/// [`MAX_HOST_WORKERS`]; not yet checked against the bound.
pub(super) fn requested_workers(requested: Option<usize>) -> usize {
    let available = std::thread::available_parallelism().map_or(1, |count| count.get());
    requested.unwrap_or(available.min(MAX_HOST_WORKERS))
}

pub(super) fn worker_count(requested: Option<usize>) -> Result<usize, FuzzCliError> {
    let workers = requested_workers(requested);
    if workers == 0 || workers > MAX_HOST_WORKERS {
        return Err(FuzzCliError::Invalid("workers must be within 1..=64"));
    }
    Ok(workers)
}

pub(super) fn deadline(ms: Option<u64>) -> Result<Option<Duration>, FuzzCliError> {
    match ms {
        None => Ok(None),
        Some(0) => Err(FuzzCliError::Invalid("deadline-ms must be positive")),
        Some(value) => Ok(Some(Duration::from_millis(value))),
    }
}

/// Writes a runner's report text to stdout.
#[cfg(not(test))]
pub(super) fn write_stdout(text: &str) -> Result<(), FuzzCliError> {
    use std::io::Write as _;
    std::io::stdout()
        .lock()
        .write_all(text.as_bytes())
        .map_err(FuzzCliError::Stdout)
}

/// Prints a runner's report text with `print!`, which the test harness
/// captures.
///
/// A write to the stdout handle goes past that capture, into the log of
/// every passing run.
#[cfg(test)]
pub(super) fn write_stdout(text: &str) -> Result<(), FuzzCliError> {
    print!("{text}");
    Ok(())
}
