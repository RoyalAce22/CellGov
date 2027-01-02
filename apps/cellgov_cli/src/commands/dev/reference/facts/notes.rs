//! The help notes that the commands on the facts tables share.

pub(super) const SHELL_NOTE: &str = "Shell quoting:
  Fact text and citations hold backticks, quotes and spaces. A file or
  standard input (-) carries them unchanged in every shell. One option of a
  command can read standard input. A single-quoted argument also works, if
  the text has no single or double quote.

Git Bash:
cellgov dev ref facts add ID --evidence disasm --cite 'CITATION' --text-file - <<'EOF'
The handler's `r3` check runs first.
EOF

PowerShell:
@'
The handler's `r3` check runs first.
'@ | cellgov dev ref facts add ID --evidence disasm --cite 'CITATION' --text-file -";

pub(super) const TABLES_NOTE: &str =
    "Run the command from the workspace root. It checks every row rule before it
writes, and a refused change writes no file. It does not resolve a citation
tag: the citation guard (cellgov_testkit, citation_guard) does. See
docs/reference/facts/README.md for the rules of a row.

Exit codes particular to this command:
  141  stdout was closed by a downstream reader";
