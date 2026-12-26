//! `docs/reference/lv1/` drift gate.
//!
//! The gate renders every generated file of the archive from
//! `cellgov_lv1_archive` and compares it to the committed copy. Under
//! `CELLGOV_REGENERATE=1` it writes them instead:
//!
//! ```text
//! CELLGOV_REGENERATE=1 cargo test -p cellgov_lv1_archive --test lv1_archive committed_archive_matches_generator
//! ```
//!
//! The firmware, PUP and kernel tables it reads are the LV2 archive's,
//! under `docs/reference/lv2/`.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use cellgov_archive::{OwnerClass, PupRow, PUP};
use cellgov_lv1_archive::{
    self as archive, GATE, HYPERCALL, HYPERCALL_GATE, HYPERCALL_REGENERATE, HYPERCALL_SITE,
    HYPERCALL_UNRESOLVED, REGENERATE, REPOSITORY, REPOSITORY_GATE, REPOSITORY_LOGGED_FIRMWARE,
    REPOSITORY_READ, REPOSITORY_REGENERATE, REPOSITORY_UNOBSERVED, SCHEMA_VERSION, SHARED_TABLES,
    TABLES,
};
use cellgov_lv2_archive::{self as lv2_archive, KernelRow, KERNEL};
use cellgov_ps3_abi::lv1::call::UNLISTED_ALIASES;
use cellgov_ps3_abi::lv1::repository::{served_nodes, ABSENT_NODES, NODES};
use cellgov_ps3_abi::lv1::table::{HYPERCALL_TABLE_ENTRIES, HYPERCALL_TABLE_SITES};

const README_TEMPLATE: &str = include_str!("templates/README.md.template");

fn archive_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/reference/lv1")
}

/// The LV2 archive, which holds the firmware, PUP and kernel tables.
fn lv2_archive_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/reference/lv2")
}

fn committed_pups() -> Vec<PupRow> {
    let text = read(&lv2_archive_dir().join(PUP.file()));
    let table = cellgov_archive::parse(&PUP, &text).unwrap_or_else(|error| panic!("{error}"));
    cellgov_archive::pup_rows(&table)
}

fn committed_kernels() -> Vec<KernelRow> {
    let text = read(&lv2_archive_dir().join(KERNEL.file()));
    let table = cellgov_archive::parse(&KERNEL, &text).unwrap_or_else(|error| panic!("{error}"));
    lv2_archive::kernel_rows(&table).unwrap_or_else(|error| panic!("{error}"))
}

fn committed_hypercall_sites() -> Vec<archive::HypercallSiteRow> {
    let text = read(&archive_dir().join(HYPERCALL_SITE.file()));
    let table = cellgov_archive::parse(&HYPERCALL_SITE, &text).unwrap_or_else(|e| panic!("{e}"));
    archive::hypercall_site_rows(&table).unwrap_or_else(|e| panic!("{e}"))
}

fn committed_repository_reads() -> Vec<archive::RepositoryReadRow> {
    let text = read(&archive_dir().join(REPOSITORY_READ.file()));
    let table = cellgov_archive::parse(&REPOSITORY_READ, &text).unwrap_or_else(|e| panic!("{e}"));
    let rerendered = cellgov_archive::render(&REPOSITORY_READ, &table.rows)
        .unwrap_or_else(|e| panic!("repository_read.tsv: {e}"));
    assert_eq!(
        rerendered, text,
        "repository_read.tsv is not byte-canonical"
    );
    archive::repository_read_rows(&table).unwrap_or_else(|e| panic!("{e}"))
}

fn fill(template: &str, subs: &[(&str, String)]) -> String {
    let mut out = template.to_string();
    for (key, value) in subs {
        let placeholder = format!("{{{{{key}}}}}");
        assert!(
            out.contains(&placeholder),
            "the template has no {placeholder}"
        );
        out = out.replace(&placeholder, value);
    }
    assert!(
        !out.contains("{{"),
        "the template has a placeholder nothing fills: {out}"
    );
    out
}

/// `items` as an English list: `a`, `a and b`, `a, b and c`.
fn prose_list(items: &[String]) -> String {
    match items {
        [] => String::new(),
        [only] => only.clone(),
        [head @ .., last] => format!("{} and {last}", head.join(", ")),
    }
}

/// The firmware versions whose kernel boot stops before its first
/// repository read, so the repository read log holds no read of theirs.
///
/// The 1.50, 1.94 and 3.70 kernels call the console construct before
/// their first repository read, and CellGov refuses that call there.
/// `repository_rows` checks the reads of a node only at a logged
/// firmware. A node or an absent key can name a firmware of this list
/// as well.
const REPOSITORY_UNLOGGED_FIRMWARE: &[&str] = &["1.50", "1.94", "3.70"];

/// Checks the firmware that the repository nodes and absent keys name.
///
/// # Panics
///
/// Panics when one of these is true:
/// - [`REPOSITORY_UNLOGGED_FIRMWARE`] is empty, so the README sentence
///   that names it names no firmware;
/// - a firmware of [`REPOSITORY_UNLOGGED_FIRMWARE`] is also logged, or no
///   committed PUP row names it;
/// - a node or an absent key names a firmware that is neither logged nor
///   unlogged.
fn check_repository_firmware(pups: &[PupRow]) {
    let known: BTreeSet<&str> = pups.iter().map(|row| row.fw.as_str()).collect();
    assert!(
        !REPOSITORY_UNLOGGED_FIRMWARE.is_empty(),
        "no firmware is unlogged; remove the README sentence that names the unlogged firmware"
    );
    for fw in REPOSITORY_UNLOGGED_FIRMWARE {
        assert!(
            !REPOSITORY_LOGGED_FIRMWARE.contains(fw),
            "firmware {fw} is both logged and unlogged"
        );
        assert!(
            known.contains(fw),
            "no committed PUP row names firmware {fw}"
        );
    }
    let named = served_nodes()
        .flat_map(|node| node.firmware)
        .chain(ABSENT_NODES.iter().flat_map(|absent| absent.firmware));
    let undeclared: BTreeSet<&str> = named
        .copied()
        .filter(|fw| {
            !REPOSITORY_LOGGED_FIRMWARE.contains(fw) && !REPOSITORY_UNLOGGED_FIRMWARE.contains(fw)
        })
        .collect();
    assert!(
        undeclared.is_empty(),
        "a repository node or absent key names firmware {undeclared:?}, which is neither \
         logged nor unlogged"
    );
}

/// The refused nodes of `reads` as a comma list, or `none` when every
/// read was answered.
fn refused_nodes(reads: &[archive::RepositoryReadRow]) -> String {
    let refused: BTreeSet<String> = reads
        .iter()
        .filter(|row| !row.answered())
        .map(|row| format!("`{}`", row.node))
        .collect();
    if refused.is_empty() {
        return "none".to_string();
    }
    refused.into_iter().collect::<Vec<_>>().join(", ")
}

#[path = "lv1_archive/refused_nodes_tests.rs"]
mod refused_nodes_tests;

fn readme(
    hypercalls: &[archive::HypercallRow],
    repository: &[archive::RepositoryRow],
    repository_reads: &[archive::RepositoryReadRow],
) -> String {
    let manifest_rows: Vec<String> = archive::manifest()
        .iter()
        .map(|row| {
            let regenerate = match row.regenerate {
                Some(command) => format!("`{command}`"),
                None => "written by hand".to_string(),
            };
            format!(
                "| `{}` | {} | {} | `{}` |",
                row.file,
                row.owner.label(),
                regenerate,
                row.gate
            )
        })
        .collect();
    let owner_rows: Vec<String> = OwnerClass::ALL
        .iter()
        .map(|c| format!("| {} | {} |", c.label(), c.meaning()))
        .collect();
    fill(
        README_TEMPLATE,
        &[
            ("regenerate", REGENERATE.to_string()),
            ("gate", GATE.to_string()),
            ("schema_version", SCHEMA_VERSION.to_string()),
            ("shared_table_dir", archive::SHARED_TABLE_DIR.to_string()),
            ("manifest_rows", manifest_rows.join("\n")),
            ("owner_rows", owner_rows.join("\n")),
            (
                "sqlite_version",
                cellgov_archive::SQLITE_VERSION.to_string(),
            ),
            ("hypercall_numbers", hypercalls.len().to_string()),
            (
                "hypercall_answered",
                hypercalls
                    .iter()
                    .filter(|row| row.state == archive::HypercallState::Answered)
                    .count()
                    .to_string(),
            ),
            (
                "hypercall_invalid",
                hypercalls
                    .iter()
                    .filter(|row| row.lv1_493 == archive::Lv1Entry::Invalid)
                    .count()
                    .to_string(),
            ),
            (
                "hypercall_past_table",
                hypercalls
                    .iter()
                    .filter(|row| row.lv1_493 == archive::Lv1Entry::PastTable)
                    .count()
                    .to_string(),
            ),
            (
                "hypercall_table_entries",
                HYPERCALL_TABLE_ENTRIES.to_string(),
            ),
            (
                "hypercall_table_sites",
                prose_list(
                    &HYPERCALL_TABLE_SITES
                        .iter()
                        .map(|site| site.firmware.to_string())
                        .collect::<Vec<_>>(),
                ),
            ),
            (
                "hypercall_unlisted",
                prose_list(
                    &UNLISTED_ALIASES
                        .iter()
                        .map(|(number, _)| number.to_string())
                        .collect::<Vec<_>>(),
                ),
            ),
            (
                "hypercall_console",
                prose_list(
                    &(0..=255u64)
                        .filter(|number| archive::hypercall_family(*number).0 == "console")
                        .map(|number| number.to_string())
                        .collect::<Vec<_>>(),
                ),
            ),
            ("hypercall_gate", HYPERCALL_GATE.to_string()),
            ("hypercall_regenerate", HYPERCALL_REGENERATE.to_string()),
            ("repository_nodes", repository.len().to_string()),
            (
                "repository_logged_firmware",
                REPOSITORY_LOGGED_FIRMWARE.join(", "),
            ),
            (
                "repository_unlogged_firmware",
                prose_list(
                    &REPOSITORY_UNLOGGED_FIRMWARE
                        .iter()
                        .map(ToString::to_string)
                        .collect::<Vec<_>>(),
                ),
            ),
            ("repository_refused", refused_nodes(repository_reads)),
            ("repository_gate", REPOSITORY_GATE.to_string()),
            ("repository_regenerate", REPOSITORY_REGENERATE.to_string()),
            ("repository_unobserved", REPOSITORY_UNOBSERVED.to_string()),
        ],
    )
}

/// The numbers CellGov's hypervisor registers a handler for.
fn registered_numbers() -> BTreeSet<u64> {
    cellgov_lv1::answered_numbers().into_iter().collect()
}

/// The numbers the committed `hypercall.tsv` calls answered.
fn committed_census_answered() -> BTreeSet<u64> {
    let text = read(&archive_dir().join(HYPERCALL.file()));
    let table = cellgov_archive::parse(&HYPERCALL, &text).unwrap_or_else(|e| panic!("{e}"));
    archive::census_answered(&table).unwrap_or_else(|e| panic!("{e}"))
}

/// The answered numbers the census is rendered with.
///
/// A regeneration takes the registrations. The gate takes the committed
/// census's own answered numbers, because the census may lag the
/// registrations until the next regeneration.
///
/// # Panics
///
/// Panics when no registration answers a committed number.
fn census_answered_numbers() -> BTreeSet<u64> {
    let registered = registered_numbers();
    if cellgov_testkit::regenerate::asked() {
        return registered;
    }
    let committed = committed_census_answered();
    let contradicted = archive::census_contradictions(&committed, &registered);
    assert!(
        contradicted.is_empty(),
        "hypercall.tsv calls {contradicted:?} answered, and no registration answers them; \
         regenerate with:\n  {REGENERATE}"
    );
    committed
}

fn rendered() -> BTreeMap<String, String> {
    let pups = committed_pups();
    let hypercalls = archive::hypercall_rows(
        &committed_hypercall_sites(),
        &pups,
        &census_answered_numbers(),
    )
    .expect("every committed hypercall site row names a committed PUP");
    let repository_reads = committed_repository_reads();
    check_repository_firmware(&pups);
    let repository = archive::repository_rows(NODES, ABSENT_NODES, &repository_reads, &pups)
        .unwrap_or_else(|e| panic!("{e}; regenerate with:\n  {REPOSITORY_REGENERATE}"));
    let mut files = BTreeMap::new();
    files.insert(
        "README.md".to_string(),
        readme(&hypercalls, &repository, &repository_reads),
    );
    files.insert(
        HYPERCALL.file(),
        archive::hypercall_tsv(&hypercalls).unwrap_or_else(|e| panic!("hypercall.tsv: {e}")),
    );
    files.insert(
        REPOSITORY.file(),
        archive::repository_tsv(&repository).unwrap_or_else(|e| panic!("repository.tsv: {e}")),
    );
    files.insert("sql/schema.sql".to_string(), archive::schema_sql());
    files.insert("sql/build.sql".to_string(), archive::build_sql());
    let names: Vec<&String> = files.keys().collect();
    let generated: Vec<String> = archive::manifest()
        .into_iter()
        .filter(|row| row.regenerate == Some(REGENERATE))
        .map(|row| row.file)
        .collect();
    assert_eq!(
        names,
        generated.iter().collect::<Vec<_>>(),
        "the generator and the manifest name different generated files"
    );
    files
}

fn read(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap_or_else(|e| {
        panic!(
            "read {}: {e}; regenerate with:\n  {REGENERATE}",
            path.display()
        )
    })
}

/// Collapse markdown table-cell padding so a formatter's column
/// alignment does not read as drift; content changes still do.
fn normalize_markdown(text: &str) -> String {
    let mut out = String::new();
    for line in text.replace("\r\n", "\n").lines() {
        let line = line.trim_end();
        if line.starts_with('|') && line.ends_with('|') {
            let cells: Vec<String> = line
                .trim_matches('|')
                .split('|')
                .map(|c| {
                    let c = c.trim();
                    if c.len() >= 3 && c.chars().all(|ch| ch == '-' || ch == ':') {
                        format!(
                            "{}---{}",
                            if c.starts_with(':') { ":" } else { "" },
                            if c.ends_with(':') { ":" } else { "" }
                        )
                    } else {
                        c.to_string()
                    }
                })
                .collect();
            out.push_str(&format!("| {} |\n", cells.join(" | ")));
        } else {
            out.push_str(line);
            out.push('\n');
        }
    }
    out
}

#[test]
fn committed_archive_matches_generator() {
    let dir = archive_dir();
    if cellgov_testkit::regenerate::asked() {
        for (name, text) in rendered() {
            let path = dir.join(name);
            let parent = path
                .parent()
                .expect("archive output has a parent directory");
            std::fs::create_dir_all(parent)
                .unwrap_or_else(|e| panic!("create {}: {e}", parent.display()));
            cellgov_testkit::regenerate::write_if_asked(&path, text);
        }
        return;
    }
    let mut stale = Vec::new();
    for (name, text) in rendered() {
        let committed = read(&dir.join(&name));
        let same = if name.ends_with(".md") {
            normalize_markdown(&committed) == normalize_markdown(&text)
        } else {
            committed == text
        };
        if !same {
            stale.push(name);
        }
    }
    assert!(
        stale.is_empty(),
        "docs/reference/lv1/ is stale in {stale:?}; regenerate with:\n  {REGENERATE}"
    );
}

#[test]
fn the_census_states_no_answer_the_registrations_contradict() {
    let registered = registered_numbers();
    let census = committed_census_answered();
    assert!(!census.is_empty(), "hypercall.tsv calls no number answered");
    assert_eq!(
        archive::census_contradictions(&census, &registered),
        Vec::<u64>::new(),
        "hypercall.tsv calls a number answered that no registration answers; \
         regenerate with:\n  {REGENERATE}"
    );
}

/// A database `build.sql` wrote in place, with the files SQLite keeps
/// beside it. It is gitignored, so it is never part of the archive.
fn is_built_database(name: &str) -> bool {
    [".db", ".db-journal", ".db-wal", ".db-shm"]
        .iter()
        .any(|suffix| name.ends_with(suffix))
}

#[test]
fn the_archive_directory_holds_exactly_the_manifest() {
    let dir = archive_dir();
    let mut present = archive_paths(&dir, &dir);
    present.sort();
    assert_eq!(
        present,
        archive::files(),
        "docs/reference/lv1/ and the manifest in cellgov_lv1_archive disagree"
    );
}

fn archive_paths(root: &Path, directory: &Path) -> Vec<String> {
    let mut paths = Vec::new();
    for entry in std::fs::read_dir(directory)
        .unwrap_or_else(|error| panic!("read {}: {error}", directory.display()))
    {
        let entry = entry.unwrap_or_else(|error| panic!("read entry: {error}"));
        let path = entry.path();
        if path.is_dir() {
            paths.extend(archive_paths(root, &path));
            continue;
        }
        let relative = path
            .strip_prefix(root)
            .expect("archive entry is below its root")
            .to_string_lossy()
            .replace('\\', "/");
        if !is_built_database(&relative) {
            paths.push(relative);
        }
    }
    paths
}

#[test]
fn committed_tables_load_and_reference_each_other() {
    let shared = SHARED_TABLES.iter().map(|spec| (spec, lv2_archive_dir()));
    let own = TABLES.iter().map(|spec| (spec, archive_dir()));
    let tables: Vec<cellgov_archive::Table> = shared
        .chain(own)
        .map(|(spec, dir)| {
            cellgov_archive::parse(spec, &read(&dir.join(spec.file())))
                .unwrap_or_else(|e| panic!("{e}"))
        })
        .collect();
    assert_eq!(tables.len(), SHARED_TABLES.len() + TABLES.len());
    cellgov_archive::check_references(&tables).unwrap_or_else(|e| panic!("{e}"));
}

#[test]
fn hypercall_site_rows_are_well_formed() {
    // An unresolved site carries no hypercall number. See the
    // cellgov_ppu::caller_census module docs for the guarantees of resolved sites.
    assert_eq!(HYPERCALL_SITE.gate, HYPERCALL_GATE);
    assert_eq!(HYPERCALL_UNRESOLVED.gate, HYPERCALL_GATE);
    let dir = archive_dir();
    let sites = committed_hypercall_sites();
    let unresolved = archive::hypercall_unresolved_rows(
        &cellgov_archive::parse(
            &HYPERCALL_UNRESOLVED,
            &read(&dir.join(HYPERCALL_UNRESOLVED.file())),
        )
        .unwrap_or_else(|error| panic!("{error}")),
    )
    .unwrap_or_else(|error| panic!("{error}"));
    let kernel_pups: BTreeSet<String> = committed_kernels()
        .into_iter()
        .map(|row| row.pup_sha256)
        .collect();
    let scanned: BTreeSet<String> = unresolved
        .iter()
        .map(|row| row.pup_sha256.clone())
        .collect();
    assert_eq!(
        scanned, kernel_pups,
        "hypercall_unresolved.tsv must name every kernel.tsv kernel"
    );
    assert!(!scanned.is_empty(), "kernel.tsv names no kernel");
    for row in &sites {
        assert!(
            scanned.contains(&row.pup_sha256),
            "hypercall site row names an unscanned kernel: {row:?}"
        );
    }
    let ascending = |list: &[u64]| list.windows(2).all(|pair| pair[0] < pair[1]);
    for row in &sites {
        assert!(
            !row.sites.is_empty() && ascending(&row.sites),
            "hypercall site row sites are empty or not ascending: {row:?}"
        );
    }
    for row in &unresolved {
        assert!(
            ascending(&row.sites),
            "hypercall unresolved row sites are not ascending: {row:?}"
        );
    }
    let pup_493: Vec<String> = committed_pups()
        .into_iter()
        .filter(|pup| pup.fw == "4.93")
        .map(|pup| pup.pup_sha256)
        .collect();
    assert_eq!(pup_493.len(), 1, "pup.tsv holds one 4.93 PUP");
    let resolved_493: BTreeMap<u64, Vec<u64>> = sites
        .iter()
        .filter(|row| row.pup_sha256 == pup_493[0])
        .map(|row| (row.number, row.sites.clone()))
        .collect();
    let unresolved_493: Vec<u64> = unresolved
        .iter()
        .filter(|row| row.pup_sha256 == pup_493[0])
        .flat_map(|row| row.sites.iter().copied())
        .collect();
    // The 4.93 kernel's `sc` block of 12 sits after the function's `blr`
    // [OFW-4.93 lv2_kernel a:0x80000000000087a0-0x80000000000087f8]. Its
    // site resolves to 12 and is not unresolved.
    let sites_of_12 = resolved_493.get(&12).cloned().unwrap_or_default();
    assert!(
        sites_of_12.contains(&0x87F8),
        "the 4.93 sites of hypercall 12 are {sites_of_12:x?}, not 0x87f8"
    );
    assert!(
        !unresolved_493.contains(&0x87F8),
        "the 4.93 census lists the site 0x87f8 as unresolved"
    );

    let answered = cellgov_lv1::answered_numbers();
    assert!(!answered.is_empty(), "cellgov_lv1 answers no hypercall");
    let check = |answered: &[u64], resolved: &BTreeMap<u64, Vec<u64>>| {
        check_answered_sites(answered, resolved, &unresolved_493)
    };
    assert_eq!(check(&answered, &resolved_493), Ok(()));
    // The 1.90 kernel calls neither number, and 4.93 calls both.
    let with_new_calls = [&answered[..], &[137, 230]].concat();
    assert_eq!(check(&with_new_calls, &resolved_493), Ok(()));
    let mut lost = resolved_493.clone();
    lost.remove(&answered[0]);
    assert_eq!(
        check(&answered, &lost),
        Err(AnsweredSiteError::NoResolvedSite(answered[0]))
    );
    let (excepted, site) = UNRESOLVED_ANSWERED_SITES_493[0];
    assert_eq!(
        check_answered_sites(&answered, &resolved_493, &[]),
        Err(AnsweredSiteError::StaleException(excepted))
    );
    let mut resolves = resolved_493;
    resolves.insert(excepted, vec![site]);
    assert_eq!(
        check(&answered, &resolves),
        Err(AnsweredSiteError::StaleException(excepted))
    );
}

/// Each answered hypercall that the census cannot resolve at 4.93, with
/// its `sc`.
///
/// The census proves no number for the `sc` of 105, although the function
/// sets r11 to 105 [OFW-4.93 lv2_kernel a:0x800000000000FC30-0x800000000000FC54].
/// The site is at a real address that a constant of the kernel can also
/// name, so the census takes the `sc` as a possible entry point.
const UNRESOLVED_ANSWERED_SITES_493: &[(u64, u64)] = &[(105, 0xFC54)];

/// Why the 4.93 sites do not support the answered hypercalls.
#[derive(Debug, Clone, PartialEq, Eq)]
enum AnsweredSiteError {
    /// CellGov answers this hypercall, and it has no resolved site at 4.93.
    NoResolvedSite(u64),
    /// This hypercall of [`UNRESOLVED_ANSWERED_SITES_493`] has a resolved
    /// site, or its `sc` is not an unresolved site.
    StaleException(u64),
}

/// Checks that the 4.93 kernel calls each hypercall of `answered`.
///
/// `resolved` holds the resolved sites of each number at 4.93, and
/// `unresolved` the sites whose number the census cannot prove.
fn check_answered_sites(
    answered: &[u64],
    resolved: &BTreeMap<u64, Vec<u64>>,
    unresolved: &[u64],
) -> Result<(), AnsweredSiteError> {
    for &(number, site) in UNRESOLVED_ANSWERED_SITES_493 {
        if resolved.contains_key(&number) || !unresolved.contains(&site) {
            return Err(AnsweredSiteError::StaleException(number));
        }
    }
    let excepted = |number| {
        UNRESOLVED_ANSWERED_SITES_493
            .iter()
            .any(|&(exception, _)| exception == number)
    };
    match answered
        .iter()
        .find(|&&number| !resolved.contains_key(&number) && !excepted(number))
    {
        Some(&number) => Err(AnsweredSiteError::NoResolvedSite(number)),
        None => Ok(()),
    }
}
