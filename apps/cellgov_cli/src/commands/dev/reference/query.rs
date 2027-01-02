//! The row output of the `cellgov dev ref` verbs, and the database query of the verbs that read.

use std::io::{self, Write};
use std::path::Path;

use cellgov_fuzz::spu_reference::to_hex;
use cellgov_ref_db::{Cell, QueryResult, RefDb, RefDbError};
use serde_json::Value;

use crate::cli::exit::{CommandError, CommandExitCode};
use crate::cli::exit_codes;
use crate::cli::parse::{Globals, GlobalsRead, OutputFormat, Reads};

/// The outcomes a query has beyond the shared 0-5 contract.
pub(super) const EXIT_CODES: &str = "Exit codes particular to this command:
  141  stdout was closed by a downstream reader";

/// The global flags that every `dev ref` verb reads.
pub(super) const GLOBALS_READ: GlobalsRead = GlobalsRead {
    vfs_root: Reads::No,
    format: Reads::Yes,
    quiet: Reads::No,
    verbose: Reads::No,
    force_ansi: Reads::No,
};

/// The directory of the archives, relative to the workspace root.
pub(super) fn reference_dir() -> &'static Path {
    Path::new("docs/reference")
}

/// Opens the database, and prints the rows that `select` reads from it.
pub(super) fn run(
    globals: &Globals,
    select: impl FnOnce(&RefDb) -> Result<QueryResult, RefDbError>,
) -> Result<CommandExitCode, CommandError> {
    let result = select(&RefDb::open(reference_dir())?)?;
    print(&result, globals)
}

pub(super) fn print(
    result: &QueryResult,
    globals: &Globals,
) -> Result<CommandExitCode, CommandError> {
    let mut out = io::BufWriter::new(io::stdout().lock());
    match render(&mut out, result, globals.format).and_then(|()| out.flush()) {
        Ok(()) => Ok(CommandExitCode::SUCCESS),
        Err(e) if e.kind() == io::ErrorKind::BrokenPipe => {
            Ok(CommandExitCode::new(exit_codes::BROKEN_PIPE))
        }
        Err(e) => Err(CommandError::ReferenceStdout(e)),
    }
}

fn render(out: &mut impl Write, result: &QueryResult, format: OutputFormat) -> io::Result<()> {
    if format == OutputFormat::Human {
        return render_text(out, result);
    }
    render_json(out, result)
}

/// Writes the column names and rows as tab-separated lines.
fn render_text(out: &mut impl Write, result: &QueryResult) -> io::Result<()> {
    writeln!(out, "{}", result.columns.join("\t"))?;
    for row in &result.rows {
        let fields: Vec<_> = row.iter().map(text).collect();
        writeln!(out, "{}", fields.join("\t"))?;
    }
    Ok(())
}

/// Writes the versioned JSON result to the output stream.
fn render_json(out: &mut impl Write, result: &QueryResult) -> io::Result<()> {
    write!(out, "{{\"format_version\":1,\"columns\":")?;
    serde_json::to_writer(&mut *out, &result.columns)?;
    write!(out, ",\"rows\":[")?;
    for (i, row) in result.rows.iter().enumerate() {
        if i != 0 {
            write!(out, ",")?;
        }
        let fields: Vec<_> = row.iter().map(json).collect();
        serde_json::to_writer(&mut *out, &fields)?;
    }
    writeln!(out, "]}}")
}

fn json(cell: &Cell) -> Value {
    match cell {
        Cell::Null => Value::Null,
        Cell::Integer(n) => Value::from(*n),
        Cell::Real(n) if n.is_finite() => Value::from(*n),
        _ => Value::String(text(cell)),
    }
}

fn text(cell: &Cell) -> String {
    match cell {
        Cell::Null => "NULL".to_owned(),
        Cell::Integer(n) => n.to_string(),
        Cell::Real(n) => n.to_string(),
        Cell::Text(s) => s.clone(),
        Cell::Blob(bytes) => format!("0x{}", to_hex(bytes)),
    }
}
