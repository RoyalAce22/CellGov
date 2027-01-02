//! Shared examples for `--help` and `docs/cli/`.

use crate::commands;

/// One command's example block.
pub(crate) struct Examples {
    /// Space-separated path below `cellgov`; empty for the root.
    pub path: &'static str,
    /// Invocations, each a complete command line.
    pub lines: &'static [&'static str],
}

/// Upper bound on one command's example block: a leaf leads with 1-3
/// invocations.
#[cfg(test)]
pub(crate) const MAX_EXAMPLES: usize = 3;

/// Every command that leads its help with invocations: the root, and
/// each leaf. A noun's help is its verb list, so nouns have no entry.
pub(crate) fn all() -> impl Iterator<Item = &'static Examples> {
    commands::EXAMPLES.iter().copied().flatten()
}

/// Finds the help examples for the space-separated command path below `cellgov`.
/// An empty path selects the root command.
///
/// # Panics
///
/// Debug builds panic when [`all`] yields:
///
/// - More than one entry for `path`.
/// - An entry for `path` whose list is empty or contains a blank line.
pub(crate) fn lines_for(path: &str) -> Option<&'static [&'static str]> {
    let mut hits = all().filter(|e| e.path == path);
    let first = hits.next()?;
    debug_assert!(
        hits.next().is_none(),
        "the commands hold a second entry for {path:?} that no lookup reaches"
    );
    debug_assert!(
        !first.lines.is_empty() && first.lines.iter().all(|l| !l.trim().is_empty()),
        "the examples of {path:?} hold nothing to show"
    );
    Some(first.lines)
}

/// The examples block as help text: a heading and one indented line per
/// invocation.
///
/// The block ends with no trailing newline. Clap's `{before-help}` slot
/// supplies the blank line that follows.
pub(crate) fn block(lines: &[&str]) -> String {
    let mut out = String::from("Examples:");
    for line in lines {
        out.push_str("\n  ");
        out.push_str(line);
    }
    out
}
