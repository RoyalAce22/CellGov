//! Convention guard: a source opens the process's stdout or stderr
//! handle only at a listed site.
//!
//! The test harness captures `print!`, `println!`, `eprint!` and
//! `eprintln!`. A write through `std::io::stdout()` or
//! `std::io::stderr()` goes past that capture. A test that reaches such
//! a write prints into the log of every passing plain `cargo test` run.
//! Each listed site states why no in-process test writes through it.
//!
//! The scan matches calls, and a `use` item that renames a handle
//! function. A handle function passed by name, as in
//! `.map(std::io::stdout)`, is out of its reach.

mod common;

use std::collections::BTreeMap;
use std::path::Path;

use common::{assert_scan_contains_guard, read, workspace_root, workspace_rs_files};
use proc_macro2::{Delimiter, TokenStream, TokenTree};

/// How a listed site keeps the in-process tests off its handle.
#[derive(Clone, Copy)]
enum Shield {
    /// Every handle call sits in an item under `#[cfg(not(test))]`.
    ///
    /// Only the crate built as a test harness drops that item. A
    /// library keeps it in its integration tests and its dependents'
    /// tests, so the scan accepts this shield only in a package with no
    /// library target. The scan checks both facts.
    NonTestItem,
    /// The reason states it. The scan checks the count, and prints the
    /// reason when the count moves.
    Reason,
}

struct Site {
    path: &'static str,
    count: usize,
    shield: Shield,
    /// Why no in-process test writes through the calls.
    reason: &'static str,
}

const SITES: [Site; 15] = [
    Site {
        path: "apps/cellgov_cli/src/commands/dev/completions.rs",
        count: 1,
        shield: Shield::Reason,
        reason: "`run` binds stdout; the tests call `write_body` with a writer of their own",
    },
    Site {
        path: "apps/cellgov_cli/src/cli/confirm.rs",
        count: 1,
        shield: Shield::Reason,
        reason: "flushes stderr after an `eprint!` prompt and writes no byte",
    },
    Site {
        path: "apps/cellgov_cli/src/commands/dev/fuzz/host.rs",
        count: 1,
        shield: Shield::NonTestItem,
        reason: "the write of the non-test build; the test build prints with `print!`",
    },
    Site {
        path: "apps/cellgov_cli/src/commands/dev/ppu_trace_replay.rs",
        count: 1,
        shield: Shield::Reason,
        reason: "`run` binds stdout; the tests call `run_to` with a buffer",
    },
    Site {
        path: "apps/cellgov_cli/src/commands/dev/reference/query.rs",
        count: 1,
        shield: Shield::Reason,
        reason: "the dev ref tests capture stdout from a child process",
    },
    Site {
        path: "apps/cellgov_cli/src/commands/status.rs",
        count: 1,
        shield: Shield::Reason,
        reason: "reads whether stderr is a terminal and writes no byte",
    },
    Site {
        path: "apps/cellgov_cli/src/commands/dev/disasm/command.rs",
        count: 1,
        shield: Shield::Reason,
        reason: "`dev disasm` binds stdout; the tests call `stream::disassemble` with a buffer",
    },
    Site {
        path: "apps/cellgov_cli/src/guest_output.rs",
        count: 1,
        shield: Shield::Reason,
        reason: "a boot shows the guest's text and the warnings of its log on stderr; a test that \
                 writes text passes a buffer to `open_on` or `ShownText`, and a test build prints \
                 the warnings with `eprintln!`",
    },
    Site {
        path: "apps/cellgov_cli/src/commands/dev/repository_census/command.rs",
        count: 1,
        shield: Shield::Reason,
        reason: "`run` binds stdout; the tests call `emit` and `write_line` with a writer of \
                 their own",
    },
    Site {
        path: "apps/cellgov_cli/src/commands/dev/spu_disasm.rs",
        count: 1,
        shield: Shield::Reason,
        reason: "`dev spu-disasm` binds stdout; the tests call `write_words` with a buffer",
    },
    Site {
        path: "crates/cellgov_log/src/tests/ending_tests.rs",
        count: 1,
        shield: Shield::Reason,
        reason: "a copy of the test binary holds the lock of stderr and writes nothing",
    },
    Site {
        path: "crates/cellgov_terminal/src/caps.rs",
        count: 2,
        shield: Shield::Reason,
        reason: "reads whether stderr is a terminal and its width, and writes no byte",
    },
    Site {
        path: "crates/cellgov_terminal/src/ending.rs",
        count: 1,
        shield: Shield::Reason,
        reason: "reports a refused Ctrl-C handler, and a test process gets its one handler",
    },
    Site {
        path: "crates/cellgov_terminal/src/interrupt.rs",
        count: 1,
        shield: Shield::Reason,
        reason: "reports a failed SIGINT re-raise on Unix, in a process that is exiting",
    },
    Site {
        path: "crates/cellgov_terminal/src/progress/bar.rs",
        count: 4,
        shield: Shield::Reason,
        reason: "the progress bar draws on stderr by contract; a bar that an in-process test \
                 starts is `Off`, or `Plain` with no totals, which writes no line inside its \
                 silence budget",
    },
];

/// Floor on the population the scan walks. A scan below the floor
/// walked nothing, and reports the same empty violation list as a clean
/// tree.
const MIN_SOURCES: usize = 200;

/// The handle functions of `std::io` this guard counts.
const HANDLES: [&str; 2] = ["stdout", "stderr"];

fn tokens_of(source: &str, label: &str) -> TokenStream {
    match source.parse() {
        Ok(stream) => stream,
        Err(e) => panic!("cannot tokenize {label}: {e}"),
    }
}

/// Whether `trees[i]` is the bracket group of a `#[cfg(not(test))]`
/// attribute.
fn is_cfg_not_test(trees: &[TokenTree], i: usize) -> bool {
    let TokenTree::Group(group) = &trees[i] else {
        return false;
    };
    let after_hash = i > 0 && matches!(&trees[i - 1], TokenTree::Punct(p) if p.as_char() == '#');
    let body: String = group
        .stream()
        .to_string()
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect();
    after_hash && group.delimiter() == Delimiter::Bracket && body == "cfg(not(test))"
}

/// Keywords that open an item or a `let` statement, once its attributes
/// and visibility are past. Such a target ends at a `;` or a brace
/// group. The list leaves out these keywords:
///
/// - `const`, which also opens a generic parameter that ends ahead of
///   the function body;
/// - `async`, which also opens a closure in a list that ends at a `,`;
/// - `union` and `macro_rules`, which are plain names outside their own
///   items.
const ITEM_KEYWORDS: [&str; 12] = [
    "enum", "extern", "fn", "impl", "let", "mod", "static", "struct", "trait", "type", "unsafe",
    "use",
];

/// Whether the tokens from `trees[start]` open an item or a `let`
/// statement: any further attributes, a visibility, then one of
/// [`ITEM_KEYWORDS`].
fn opens_item(trees: &[TokenTree], start: usize) -> bool {
    let mut i = start;
    // A further attribute is a `#` and its bracket group.
    while matches!(trees.get(i), Some(TokenTree::Punct(p)) if p.as_char() == '#') {
        i += 2;
    }
    if matches!(trees.get(i), Some(TokenTree::Ident(kw)) if kw == "pub") {
        i += 1;
        // The restriction of `pub(crate)` or `pub(super)`.
        if matches!(
            trees.get(i),
            Some(TokenTree::Group(scope)) if scope.delimiter() == Delimiter::Parenthesis
        ) {
            i += 1;
        }
    }
    matches!(
        trees.get(i),
        Some(TokenTree::Ident(kw)) if ITEM_KEYWORDS.contains(&kw.to_string().as_str())
    )
}

/// Records the line of every handle call in `stream`, and whether the
/// call sits in an item under `#[cfg(not(test))]`.
///
/// A call is a handle name followed by an empty argument list. A handle
/// name followed by `as` in a `use` item counts as a call too, since a
/// call through the new name is out of the match. A raw identifier,
/// `r#stdout`, matches as its plain name. The match skips these
/// spellings:
///
/// - a method, such as `Command::stdout(Stdio::piped())` or
///   `output.stdout`, after a `.`;
/// - a declaration, `fn stdout()`, after `fn`.
///
/// A `#[cfg(not(test))]` attribute on an item or a `let` statement
/// covers the tokens after it up to the first `;` or brace group at its
/// level. An item whose body reaches past that point leaves the rest
/// uncovered. The attribute covers nothing on any other target: a match
/// arm, a field, a list element or a generic parameter can end at a
/// `,`, and the test build compiles the sibling after it. Both misses
/// err toward a red guard.
fn walk(stream: TokenStream, non_test: bool, in_use: bool, out: &mut Vec<(usize, bool)>) {
    let trees: Vec<TokenTree> = stream.into_iter().collect();
    let mut gate_open = false;
    let mut use_open = in_use;
    for (i, tree) in trees.iter().enumerate() {
        let covered = non_test || gate_open;
        match tree {
            TokenTree::Group(group) => {
                if is_cfg_not_test(&trees, i) {
                    gate_open |= opens_item(&trees, i + 1);
                    continue;
                }
                walk(group.stream(), covered, use_open, out);
                if group.delimiter() == Delimiter::Brace {
                    gate_open = false;
                }
                continue;
            }
            TokenTree::Punct(p) => {
                if p.as_char() == ';' {
                    gate_open = false;
                    use_open = false;
                }
                continue;
            }
            TokenTree::Literal(_) => continue,
            TokenTree::Ident(ident) => {
                let name = ident.to_string();
                if name == "use" {
                    // `use<..>` lists what an `impl Trait` type captures,
                    // and opens no `use` item.
                    use_open = !matches!(
                        trees.get(i + 1),
                        Some(TokenTree::Punct(p)) if p.as_char() == '<'
                    );
                    continue;
                }
                if !HANDLES.contains(&name.strip_prefix("r#").unwrap_or(&name)) {
                    continue;
                }
                let called = matches!(
                    trees.get(i + 1),
                    Some(TokenTree::Group(args))
                        if args.delimiter() == Delimiter::Parenthesis && args.stream().is_empty()
                );
                let renamed = use_open
                    && matches!(trees.get(i + 1), Some(TokenTree::Ident(kw)) if kw == "as");
                let after_dot_or_fn = i > 0
                    && match &trees[i - 1] {
                        TokenTree::Punct(p) => p.as_char() == '.',
                        TokenTree::Ident(keyword) => keyword == "fn",
                        _ => false,
                    };
                if (called || renamed) && !after_dot_or_fn {
                    out.push((ident.span().start().line, covered));
                }
            }
        }
    }
}

/// The handle calls in `source`: each call's line, and whether it sits
/// in an item under `#[cfg(not(test))]`. The token stream carries no
/// comment and no string body, so prose that names a handle is no call.
fn handle_calls(source: &str, label: &str) -> Vec<(usize, bool)> {
    let mut out = Vec::new();
    walk(tokens_of(source, label), false, false, &mut out);
    out
}

/// Whether a manifest gives its package a `lib` table, in any spelling
/// Cargo builds a library target from.
///
/// Those spellings are:
///
/// - a `[lib]` header, which may carry space inside the brackets, a
///   quoted key or a comment after it;
/// - a `lib` key of the root table, as an inline table or a dotted key.
///
/// The match reads line by line. It reads no escape in a quoted key. In
/// a string or an array that spans lines, a line that reads `[lib]`
/// counts as the header, and a line that starts with `[` ends the root
/// table.
fn declares_lib_table(manifest: &str) -> bool {
    let mut in_root_table = true;
    manifest.lines().any(|line| {
        // A `#` opens a comment unless a string holds it. A `lib` header
        // or key holds none, so all of it stands ahead of the first `#`.
        let head: String = line
            .split('#')
            .next()
            .unwrap_or_default()
            .chars()
            .filter(|c| !c.is_whitespace() && !matches!(c, '"' | '\''))
            .collect();
        if head.starts_with('[') {
            in_root_table = false;
            return head == "[lib]";
        }
        in_root_table && (head.starts_with("lib=") || head.starts_with("lib."))
    })
}

/// The manifest of the package that holds `rel`, when that package has a
/// library target.
///
/// The package is the nearest directory above `rel` with a `Cargo.toml`.
/// It has a library target when it has a `src/lib.rs` or its manifest
/// has a `lib` table, which [`declares_lib_table`] reads.
fn library_manifest(root: &Path, rel: &str) -> Option<String> {
    let file = root.join(rel);
    let package = file
        .ancestors()
        .skip(1)
        .take_while(|dir| dir.starts_with(root))
        .find(|dir| dir.join("Cargo.toml").is_file())
        .unwrap_or_else(|| panic!("{rel}: no Cargo.toml above it inside the workspace"));
    let manifest = package.join("Cargo.toml");
    let lib_table = declares_lib_table(&read(&manifest));
    (lib_table || package.join("src/lib.rs").is_file()).then(|| {
        manifest
            .strip_prefix(root)
            .unwrap_or(&manifest)
            .to_string_lossy()
            .replace('\\', "/")
    })
}

/// Every call spelling a source produces, and the near misses the
/// matcher must ignore.
const MATCHER_SAMPLE: &str = r#"
use std::io::{stderr, stdout, Write};
use std::io::stdout as out;
fn f(output: Output) {
    std::io::stdout().lock().write_all(b"x").unwrap();
    let _ = writeln!(io::stderr(), "y");
    stdout().flush().unwrap();
    std::io::IsTerminal::is_terminal(&stderr());
    r#stdout().flush().unwrap();
    out().flush().unwrap();
    let child = Command::new("x").stdout(Stdio::piped()).stderr(Stdio::null());
    let text = output.stdout;
    let pipe = term.stdout();
    Command::stdout(&mut command, Stdio::piped());
    let stdout = 1u8; let n = stdout as u16;
    #[cfg(not(test))]
    let _ = std::io::stderr();
    let _ = std::io::stderr();
    // std::io::stdout() named in a comment is no call.
    println!("std::io::stderr() named in a string is no call");
}
fn stdout() {}
fn r#stderr() {}
#[cfg(not(test))]
#[inline]
fn g() {
    use std::io::{stderr as err, Write};
    std::io::stdout().flush().unwrap();
}
#[cfg(test)]
fn g() { std::io::stdout().flush().unwrap(); }
fn h() { std::io::stderr().flush().unwrap(); }
fn k(kind: Kind) {
    match kind {
        #[cfg(not(test))]
        Kind::A => drop(std::io::stdout()),
        Kind::B => drop(std::io::stderr()),
    }
}
#[cfg(not(test))]
pub(crate) fn p() { std::io::stdout().flush().unwrap(); }
fn q<#[cfg(not(test))] const N: usize>() { std::io::stderr().flush().unwrap(); }
fn r(stderr: u8) -> impl Sized + use<> { stderr as u16 }
fn s(stdout: bool) { if stdout {} }
[cfg(not(test))] fn w() { std::io::stderr(); }
#[cfg(not(test))] enum E { A = std::io::stdout().len() }
#[cfg(not(test))] extern "C" fn x() { std::io::stdout(); }
#[cfg(not(test))] impl T { fn m() { std::io::stdout(); } }
#[cfg(not(test))] mod m { fn n() { std::io::stdout(); } }
#[cfg(not(test))] static S: fn() = { std::io::stdout(); f };
#[cfg(not(test))] struct S([u8; { std::io::stdout(); 1 }]);
#[cfg(not(test))] trait T { fn d() { std::io::stdout(); } }
#[cfg(not(test))] type A = [u8; { std::io::stdout(); 1 }];
#[cfg(not(test))] unsafe fn u() { std::io::stdout(); }
#[cfg(not(test))] use std::io::stdout as o;
"#;

#[test]
fn the_matcher_sees_every_call_spelling_and_leaves_the_near_misses_alone() {
    assert_eq!(
        handle_calls(MATCHER_SAMPLE, "the matcher sample"),
        [
            (3, false),
            (5, false),
            (6, false),
            (7, false),
            (8, false),
            (9, false),
            (17, true),
            (18, false),
            (27, true),
            (28, true),
            (31, false),
            (32, false),
            (36, false),
            (37, false),
            (41, true),
            (42, false),
            (45, false),
            (46, true),
            (47, true),
            (48, true),
            (49, true),
            (50, true),
            (51, true),
            (52, true),
            (53, true),
            (54, true),
            (55, true),
        ]
    );
}

/// Manifest lines, and whether they give the package a `lib` table.
/// Cargo builds a library target from the lines of a `true` row, and
/// none from the lines of a `false` row.
const LIB_TABLE_SAMPLES: [(&str, bool); 13] = [
    ("# [lib]\n[package]", false),
    ("[ lib ]", true),
    (r#"["lib"]"#, true),
    ("['lib']", true),
    ("[[bin]]\nname = \"lib\"", false),
    ("[features]\nlib = []", false),
    ("[lib]", true),
    ("[lib] # the library half", true),
    ("[package.metadata.lib]", false),
    ("[package]\nlib = { path = \"src/a.rs\" }", false),
    ("libs = []\n[package]", false),
    ("lib = { path = \"src/a.rs\" }\n[package]", true),
    ("lib.path = \"src/a.rs\"\n[package]", true),
];

#[test]
fn a_library_target_is_read_from_the_root_file_or_any_spelling_of_the_lib_table() {
    for (manifest, declared) in LIB_TABLE_SAMPLES {
        assert_eq!(declares_lib_table(manifest), declared, "{manifest:?}");
    }

    // Each package's manifest, whether it has a `src/lib.rs`, and
    // whether Cargo builds a library from it. `moved` declares its
    // library in the manifest alone, and `rooted` by the root file alone.
    let packages = [
        (
            "binary",
            "[[bin]]\nname = \"binary\"\npath = \"src/main.rs\"\n",
            false,
            false,
        ),
        (
            "moved",
            "[lib] # the library half\npath = \"src/root.rs\"\n",
            false,
            true,
        ),
        ("rooted", "[package]\nname = \"rooted\"\n", true, true),
    ];
    let scratch = cellgov_testkit::scratch::scratch_labeled("console_handle_library_target");
    let write = |path: &Path, text: &str| {
        std::fs::write(path, text)
            .unwrap_or_else(|e| panic!("cannot write {}: {e}", path.display()));
    };
    for (package, manifest, root_file, library) in packages {
        let src = scratch.join(package).join("src");
        std::fs::create_dir_all(&src)
            .unwrap_or_else(|e| panic!("cannot create {}: {e}", src.display()));
        write(&scratch.join(package).join("Cargo.toml"), manifest);
        if root_file {
            write(&src.join("lib.rs"), "");
        }
        assert_eq!(
            library_manifest(&scratch, &format!("{package}/src/cli/entry.rs")),
            library.then(|| format!("{package}/Cargo.toml")),
            "{package}"
        );
    }
}

#[test]
fn every_stdout_or_stderr_handle_sits_at_a_listed_site() {
    let root = workspace_root();
    let files = workspace_rs_files(root);
    assert!(
        files.len() >= MIN_SOURCES,
        "gate went vacuous: only {} source file(s) found, expected at least {MIN_SOURCES}",
        files.len()
    );
    assert_scan_contains_guard(root, &files, "console_handle_guard.rs");

    let mut found: BTreeMap<String, Vec<(usize, bool)>> = BTreeMap::new();
    for file in &files {
        let rel = file
            .strip_prefix(root)
            .unwrap_or(file)
            .to_string_lossy()
            .replace('\\', "/");
        let calls = handle_calls(&read(file), &rel);
        if !calls.is_empty() {
            found.insert(rel, calls);
        }
    }

    let mut violations = Vec::new();
    for (rel, calls) in &found {
        let lines: Vec<usize> = calls.iter().map(|&(line, _)| line).collect();
        let Some(site) = SITES.iter().find(|site| site.path == rel) else {
            violations.push(format!("  {rel}: handle call(s) at lines {lines:?}\n"));
            continue;
        };
        if site.count != calls.len() {
            violations.push(format!(
                "  {rel}: {} handle call(s) at lines {lines:?}; SITES lists {}. Read its \
                 reason again: {}\n",
                calls.len(),
                site.count,
                site.reason
            ));
        }
        if let Shield::NonTestItem = site.shield {
            if let Some(manifest) = library_manifest(root, rel) {
                violations.push(format!(
                    "  {rel}: SITES shields it as a `#[cfg(not(test))]` item, but its \
                     package ({manifest}) has a library target, whose integration tests and \
                     dependents' tests compile that item. State a reason instead: {}\n",
                    site.reason
                ));
            }
            let open: Vec<usize> = calls
                .iter()
                .filter(|&&(_, non_test)| !non_test)
                .map(|&(line, _)| line)
                .collect();
            if !open.is_empty() {
                violations.push(format!(
                    "  {rel}: handle call(s) at lines {open:?} sit outside a \
                     `#[cfg(not(test))]` item, and SITES says every call does: {}\n",
                    site.reason
                ));
            }
        }
    }
    for site in &SITES {
        if !found.contains_key(site.path) {
            violations.push(format!(
                "  {}: listed in SITES, opens no handle\n",
                site.path
            ));
        }
    }
    assert!(
        violations.is_empty(),
        "a source opens stdout or stderr outside the listed sites. A test that \
         reaches such a write prints past the test harness's capture. Print \
         with `print!` or `eprint!`, or take a writer and let the tests pass a \
         buffer; a new site goes in SITES with the reason no test writes \
         through it:\n{}",
        violations.concat()
    );
}
