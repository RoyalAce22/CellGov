//! Narrowing a determinism break to the first divergent step, by two
//! traced re-runs of the boot.

use std::path::PathBuf;

use cellgov_compare::bench::BenchBootResult;

use super::options::BenchOptions;

/// Re-run step limit. `DeterminismCheck` records one hash per retired instruction.
/// Past this limit, the report gives the operator the commands to localize the break.
const LOCALIZE_MAX_STEPS: usize = 25_000;

/// Localize a determinism break to its first divergent step.
///
/// Reports identical traces if `DeterminismCheck` fails to reproduce the break.
/// The limit uses the longer measurement because a divergence can change the step count.
pub(super) fn locate_divergence(
    opts: BenchOptions<'_>,
    runs: &[BenchBootResult],
) -> Result<Vec<String>, crate::cli::exit::CommandError> {
    let steps = runs.iter().map(|r| r.steps).max().unwrap_or(0);
    if steps > LOCALIZE_MAX_STEPS {
        return Ok(manual_localization_lines(opts, steps));
    }
    // Print before the traced boots because they are slow and have no progress bar.
    println!(
        "    diverge: re-running the boot twice under --save-state-trace to localize the \
         break; this is slower than the measurement was"
    );
    let pid = std::process::id();
    let paths: Vec<PathBuf> = (0..2)
        .map(|i| std::env::temp_dir().join(format!("cellgov-bench-diverge-{pid}-{i}.state")))
        .collect();
    let mut traces = Vec::with_capacity(paths.len());
    for (i, path) in paths.iter().enumerate() {
        match traced_rerun(opts, i, path) {
            Ok(bytes) => traces.push(bytes),
            Err(refusal) => {
                // Ahead of the interrupt check, so an interrupted run
                // still deletes its traces.
                cleanup_traces(&paths);
                if let Some(status) = refusal.status {
                    crate::cli::exit::propagate_interrupt(status)?;
                }
                return Ok(refusal.lines);
            }
        }
    }
    cleanup_traces(&paths);
    Ok(vec![format_diverge(&cellgov_compare::diverge(
        &traces[0], &traces[1],
    ))])
}

fn manual_localization_lines(opts: BenchOptions<'_>, steps: usize) -> Vec<String> {
    let mut out = vec![format!(
        "diverge: not run automatically -- the boot retires {steps} steps, past the \
         {LOCALIZE_MAX_STEPS} a traced re-run is affordable at. Localize it by hand:"
    )];
    for i in 0..2 {
        let argv = localization_command_argv(opts, i, &format!("run{i}.state"));
        out.push(format!("  {}", render_command(&argv)));
    }
    out.push("  cellgov diff diverge run0.state run1.state".to_string());
    out
}

/// Why a traced re-run produced no trace.
struct RerunRefusal {
    lines: Vec<String>,
    /// The child's exit status when it ran and failed, which may carry
    /// an interrupt to pass on.
    status: Option<std::process::ExitStatus>,
}

impl RerunRefusal {
    fn line(line: String) -> Self {
        Self {
            lines: vec![line],
            status: None,
        }
    }
}

fn traced_rerun(
    opts: BenchOptions<'_>,
    i: usize,
    path: &std::path::Path,
) -> Result<Vec<u8>, RerunRefusal> {
    let Some(text) = path.to_str() else {
        return Err(RerunRefusal::line(format!(
            "cannot localize: the temporary trace path {} is not valid UTF-8",
            path.display()
        )));
    };
    let exe = std::env::current_exe()
        .map_err(|e| RerunRefusal::line(format!("cannot localize: current_exe: {e}")))?;
    let mut cmd = std::process::Command::new(exe);
    let argv = localization_command_argv(opts, i, text);
    cmd.args(&argv[1..]);
    let o = cmd.output().map_err(|e| {
        RerunRefusal::line(format!("cannot localize: spawning the traced re-run: {e}"))
    })?;
    if !o.status.success() {
        let mut lines = vec![format!(
            "cannot localize: the traced re-run exited {:?}",
            o.status.code()
        )];
        lines.extend(stderr_tail(&o.stderr));
        return Err(RerunRefusal {
            lines,
            status: Some(o.status),
        });
    }
    std::fs::read(path).map_err(|e| {
        RerunRefusal::line(format!("cannot localize: reading {}: {e}", path.display()))
    })
}

fn localization_command_argv(
    mut opts: BenchOptions<'_>,
    diagnostic_index: usize,
    trace_path: &str,
) -> Vec<String> {
    // Keep diagnostic boot indices outside the measurement range in captured logs.
    opts.run_index += 1000 + diagnostic_index;
    let mut cmd = std::process::Command::new("cellgov");
    opts.encode_to_command(&mut cmd);
    cmd.arg("--save-state-trace").arg(trace_path);
    std::iter::once("cellgov".to_string())
        .chain(cmd.get_args().map(|arg| arg.to_string_lossy().into_owned()))
        .collect()
}

fn render_command(argv: &[String]) -> String {
    argv.iter()
        .map(|arg| {
            if arg
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || "_-./:=+".contains(c))
            {
                arg.clone()
            } else {
                quote_command_arg(arg)
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(windows)]
fn quote_command_arg(arg: &str) -> String {
    format!("'{}'", arg.replace('\'', "''"))
}

#[cfg(not(windows))]
fn quote_command_arg(arg: &str) -> String {
    format!("'{}'", arg.replace('\'', "'\"'\"'"))
}

/// Keeps the end of stderr because a witness block can precede the refusal.
fn stderr_tail(stderr: &[u8]) -> Vec<String> {
    const TAIL_LINES: usize = 8;
    let text = String::from_utf8_lossy(stderr);
    let mut tail: Vec<String> = text
        .lines()
        .rev()
        .take(TAIL_LINES)
        .map(|l| format!("  {l}"))
        .collect();
    tail.reverse();
    tail
}

fn cleanup_traces(paths: &[PathBuf]) {
    for path in paths {
        drop(std::fs::remove_file(path));
    }
}

fn format_diverge(report: &cellgov_compare::DivergeReport) -> String {
    use cellgov_compare::{DivergeField, DivergeReport};
    match report {
        DivergeReport::SchemeMismatch { kind, a, b } => format!(
            "diverge: the two traced re-runs recorded two {kind} state-hash schemes \
             (a=0x{a:016x}, b=0x{b:016x}); no record was compared"
        ),
        DivergeReport::Identical { count } => format!(
            "diverge: the two traced re-runs matched over {count} state-hash record(s); \
             the break did not reproduce under DeterminismCheck mode"
        ),
        DivergeReport::Differs {
            stream,
            step,
            a_pc,
            b_pc,
            a_hash,
            b_hash,
            field,
        } => {
            let field = match field {
                DivergeField::Pc => "pc",
                DivergeField::Hash => "hash",
            };
            format!(
                "diverge: first divergent step={step} unit={stream} field={field} \
                 a_pc=0x{a_pc:x} b_pc=0x{b_pc:x} a_hash=0x{a_hash:x} b_hash=0x{b_hash:x}"
            )
        }
        DivergeReport::LengthDiffers {
            stream,
            common_count,
            a_count,
            b_count,
        } => format!(
            "diverge: the traced re-runs agreed over {common_count} {stream} record(s) then \
             ran to different lengths (a={a_count}, b={b_count})"
        ),
        DivergeReport::CorruptTrace {
            common_count,
            a_error,
            b_error,
        } => {
            let a = a_error
                .as_ref()
                .map_or_else(|| "ok".to_string(), ToString::to_string);
            let b = b_error
                .as_ref()
                .map_or_else(|| "ok".to_string(), ToString::to_string);
            format!(
                "diverge: a traced re-run failed to decode after {common_count} record(s), so \
                 nothing past the cut was compared (a: {a}, b: {b})"
            )
        }
    }
}

#[cfg(test)]
#[path = "tests/divergence_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "tests/localization_command_tests.rs"]
mod localization_command_tests;
