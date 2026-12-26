//! Dispatch and row output for `cellgov dev ref`.

use std::io::{self, Write};
use std::path::Path;

use cellgov_fuzz::spu_reference::to_hex;
use cellgov_ref_db::{Cell, QueryResult, RefDb, RefDbError};
use serde_json::Value;

use super::exit::{CommandError, CommandExitCode};
use super::exit_codes;
use super::parse::ref_db::{FactCommand, FactQuery, Lv1, Lv2, RefCommand};
use super::parse::OutputFormat;
use super::ref_facts;

pub(crate) fn run(
    command: &RefCommand,
    format: OutputFormat,
) -> Result<CommandExitCode, CommandError> {
    let reference = Path::new("docs/reference");
    let result = match command {
        // A build of the database fails on tables that break a rule, so `check` reads the text.
        RefCommand::Facts(FactCommand::Table(command)) => ref_facts::run(reference, command)?,
        RefCommand::Facts(FactCommand::Query(args)) => facts(&RefDb::open(reference)?, args)?,
        RefCommand::Lv1(args) => lv1(&RefDb::open(reference)?, args)?,
        RefCommand::Lv2(args) => lv2(&RefDb::open(reference)?, args)?,
        RefCommand::Sql { query } => RefDb::open(reference)?.sql(&query.join(" "))?,
    };
    let mut out = io::BufWriter::new(io::stdout().lock());
    match render(&mut out, &result, format).and_then(|()| out.flush()) {
        Ok(()) => Ok(CommandExitCode::SUCCESS),
        Err(e) if e.kind() == io::ErrorKind::BrokenPipe => {
            Ok(CommandExitCode::new(exit_codes::BROKEN_PIPE))
        }
        Err(e) => Err(CommandError::ReferenceStdout(e)),
    }
}

fn lv1(db: &RefDb, args: &Lv1) -> Result<QueryResult, RefDbError> {
    match args {
        Lv1::List {
            repository: true,
            fw,
            ..
        } => db.repository(fw.as_deref()),
        Lv1::List { fw, state, .. } => db.hypercalls(fw.as_deref(), state.as_deref()),
        Lv1::Show {
            repository: true,
            key,
        } => db.node(key),
        Lv1::Show { key, .. } => db.hypercall(key),
        Lv1::Find { address, fw } => db.find_lv1(*address, fw.as_deref()),
    }
}

fn lv2(db: &RefDb, args: &Lv2) -> Result<QueryResult, RefDbError> {
    match args {
        Lv2::List {
            firmware: true, fw, ..
        } => db.firmware(fw.as_deref()),
        Lv2::List { pups: true, fw, .. } => db.pups(fw.as_deref()),
        Lv2::List { fw, fidelity, .. } => db.syscalls(fw.as_deref(), fidelity.as_deref(), None),
        Lv2::Show { key } => db.syscall(key),
        Lv2::Find { fragment, fw } => db.syscalls(fw.as_deref(), None, fragment.as_deref()),
    }
}

fn facts(db: &RefDb, args: &FactQuery) -> Result<QueryResult, RefDbError> {
    match args {
        FactQuery::List {
            tag,
            image,
            fw,
            all,
        } => db.facts(tag.as_deref(), image.as_deref(), fw.as_deref(), *all),
        FactQuery::Show { id, all } => db.fact(id, *all),
        FactQuery::Find {
            address: (lo, hi),
            all,
        } => db.find_facts(*lo, *hi, *all),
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
