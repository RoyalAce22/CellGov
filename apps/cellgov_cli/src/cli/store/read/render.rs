//! How a read command renders its report.

use std::path::Path;

use crate::cli::exit::CommandError;
use crate::cli::parse::OutputFormat;

use super::host_text::{to_json, StoreDoc};

fn emit_json<T: StoreDoc>(store: &Path, doc: &T) -> Result<(), CommandError> {
    let text = to_json(store, doc)
        .map_err(|error| CommandError::failed(format!("rendering the report as JSON: {error}")))?;
    println!("{text}");
    Ok(())
}

/// Prints `doc` as JSON, or runs `human`. `store` is the root of the store
/// that `doc` describes.
pub(super) fn emit<T: StoreDoc>(
    format: OutputFormat,
    store: &Path,
    doc: &T,
    human: impl FnOnce(),
) -> Result<(), CommandError> {
    match format {
        OutputFormat::Json => emit_json(store, doc),
        OutputFormat::Human => {
            human();
            Ok(())
        }
    }
}

/// A byte count in the unit an operator reads at a glance.
pub(super) fn human_bytes(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit + 1 < UNITS.len() {
        value /= 1024.0;
        unit += 1;
    }
    // One decimal place rounds a figure just under the next unit up to
    // `1024.0`, which reads as a quantity that unit already covers.
    if unit + 1 < UNITS.len() && (value * 10.0).round() >= 10_240.0 {
        value /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{bytes} B")
    } else {
        format!("{value:.1} {}", UNITS[unit])
    }
}
