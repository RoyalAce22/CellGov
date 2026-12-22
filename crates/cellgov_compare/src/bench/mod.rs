//! Bench result transport, anchor comparison, and the verdict over repeat runs. The caller computes throughput.

mod anchor;
mod result_line;
mod runs;

#[cfg(test)]
#[path = "tests/test_fixtures.rs"]
mod test_fixtures;

pub use anchor::{
    anchor_from_measurement, hold_against_anchor, load_anchor, load_optional_json, AnchorLoadError,
    AnchorMeasurement, AnchorVerdict, JsonLoadError, MeasuredRun,
};
pub use result_line::{
    format_bench_result, parse_bench_result, BenchBootResult, BenchLineWarning, ParseBenchError,
    ParsedBenchLine, BENCH_RESULT_PREFIX,
};
pub use runs::{classify_runs, determinism_disagreements, BenchGate};
