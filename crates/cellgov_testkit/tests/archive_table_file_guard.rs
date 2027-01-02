//! Convention guard: one module of the CLI finds, reads and writes the
//! archive table files.
//!
//! No other shipped source of `cellgov_cli` asks a `TableSpec` for its file.

mod common;

use common::{is_test_file, read, rs_files_under, workspace_root};

const CLI: &str = "apps/cellgov_cli/src";
const OWNER: &str = "apps/cellgov_cli/src/commands/dev/table_files.rs";

/// The two forms of a use of `TableSpec::file`. No other type of the CLI has
/// a method of that name.
const USES: [&str; 2] = [".file()", "TableSpec::file"];

/// The lines of `source` that use `TableSpec::file` outside a comment.
fn uses(source: &str) -> Vec<usize> {
    source
        .lines()
        .enumerate()
        .filter(|(_, line)| {
            line.split("//")
                .next()
                .is_some_and(|code| USES.iter().any(|form| code.contains(form)))
        })
        .map(|(index, _)| index + 1)
        .collect()
}

#[test]
fn only_the_shared_module_asks_a_table_spec_for_its_file() {
    let root = workspace_root();
    let mut files = Vec::new();
    rs_files_under(&root.join(CLI), &mut files);
    let mut owner_uses = 0;
    let mut offenders = Vec::new();
    for path in &files {
        let name = path
            .strip_prefix(root)
            .expect("the scan starts at the root");
        if is_test_file(name) {
            continue;
        }
        let name = name.to_string_lossy().replace('\\', "/");
        let lines = uses(&read(path));
        if name == OWNER {
            owner_uses = lines.len();
        } else {
            offenders.extend(lines.into_iter().map(|line| format!("{name}:{line}")));
        }
    }
    assert!(
        owner_uses > 0,
        "{OWNER} no longer asks a table for its file"
    );
    assert!(
        offenders.is_empty(),
        "these lines find an archive table file on their own; use {OWNER}: {offenders:?}"
    );
}

#[test]
fn a_use_in_code_is_found_and_one_in_a_comment_is_not() {
    let source = "\
        let path = dir.join(KERNEL.file());\n\
        // KERNEL.file()\n\
        let f = log.files();\n\
        let names = specs.iter().map(TableSpec::file);\n";
    assert_eq!(uses(source), [1, 4]);
}
