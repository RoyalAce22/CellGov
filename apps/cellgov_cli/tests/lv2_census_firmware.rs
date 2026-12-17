//! Reproduces the committed LV2 census and the committed hypercall site
//! tables of the LV1 archive from the operator-owned installed firmware.
//!
//! Each test runs one `cellgov` child per `kernel.tsv` row. A child folds
//! its rows into the tables it finds in its output directory, so each
//! child writes to a directory of its own. The test then folds the
//! children's rows together in `kernel.tsv` order, with the merge rules
//! the commands apply. The LV2 census test then runs one more child into
//! a copy of the committed tables, and that child's fold leaves each
//! table byte-identical.
//!
//! `CELLGOV_CENSUS_JOBS` sets how many children run at once (floor 1).
//! The default is half the host's threads, and at most one child for
//! each [`PER_CHILD_BYTES`] of free memory.

#[path = "common/boot_slots.rs"]
mod boot_slots;

use boot_slots::BootSlots;
use cellgov_testkit::paths::workspace_root;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};

use cellgov_install::manifest::{sha256_of, Sha256};
use cellgov_install::store::{ArtifactKind, InstallRecord, StoreLayout, DEFAULT_VFS_ROOT};
use cellgov_lv1_archive::{
    self as lv1_archive, HypercallCensus, HYPERCALL_REGENERATE, HYPERCALL_SITE,
    HYPERCALL_UNRESOLVED,
};
use cellgov_lv2_archive::{
    self as archive, ExtractedRows, KernelRow, PupExtraction, PupRow, TableSpec, CAPABILITY_GATE,
    KERNEL, PUP, STUB, SUBENTRY,
};
use cellgov_testkit::scratch::scratch_labeled;

/// Overrides how many census children run at once.
const JOBS_ENV: &str = "CELLGOV_CENSUS_JOBS";

/// The memory budget of one census child. In the release build, the
/// 4.93 kernel's `hypercall-census` child commits at most 290 MB, and
/// its `lv2-census` child 10 MB.
const PER_CHILD_BYTES: u64 = 1024 * 1024 * 1024;

fn read(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap_or_else(|error| panic!("read {}: {error}", path.display()))
}

/// One installed firmware entry's stored kernel.
struct StoredKernel {
    fw: String,
    pup_sha256: String,
    path: PathBuf,
}

/// The stored kernel of every installed firmware entry that has one.
fn stored_kernels(root: &Path) -> Vec<StoredKernel> {
    let layout = StoreLayout::new(root.join(DEFAULT_VFS_ROOT));
    let records = layout.installs_dir().join(ArtifactKind::Firmware.as_str());
    let entries = std::fs::read_dir(&records)
        .unwrap_or_else(|e| panic!("read firmware install records {}: {e}", records.display()));
    let mut kernels = Vec::new();
    for entry in entries {
        let path = entry
            .unwrap_or_else(|e| panic!("read an entry of {}: {e}", records.display()))
            .path();
        if !path
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| n.ends_with(".install.toml"))
        {
            continue;
        }
        let record = InstallRecord::parse(&read(&path))
            .unwrap_or_else(|e| panic!("parse {}: {e}", path.display()));
        let Some(kernel) = record.core_os.as_ref().and_then(|c| c.kernel.as_ref()) else {
            continue;
        };
        let entry_dir = layout.resolve_store_path(&record.artifact.store_path);
        kernels.push(StoredKernel {
            fw: record.artifact.version.clone(),
            pup_sha256: record.source.sha256.to_hex(),
            path: kernel.path_in(&entry_dir),
        });
    }
    kernels
}

/// The kernel a `kernel.tsv` row re-extracts from.
///
/// - The store entry installed from the row's PUP.
/// - Else `$CELLGOV_DUMPS_DIR/lv2-census/<pup sha256>/lv2_kernel.self`,
///   for a PUP the store does not hold. To fill it, install that PUP
///   into a scratch store with `cellgov firmware install <PUP> --output
///   <dir>`, `CELLGOV_KEYS` naming the vault, then copy the entry's
///   `core_os/lv2_kernel.self` there.
/// - Else the store entry of the row's firmware version, installed from
///   another PUP. The re-extracted `kernel.tsv` row names the kernel's
///   SHA-256, so the comparison below fails on a kernel that differs.
///
/// # Panics
///
/// When none of the three holds a kernel, naming the firmware.
fn kernel_for(row: &KernelRow, fw: &str, stored: &[StoredKernel]) -> PathBuf {
    if let Some(k) = stored.iter().find(|k| k.pup_sha256 == row.pup_sha256) {
        return k.path.clone();
    }
    if let Some(dumps) = std::env::var_os("CELLGOV_DUMPS_DIR") {
        let supplied = PathBuf::from(dumps)
            .join("lv2-census")
            .join(&row.pup_sha256)
            .join("lv2_kernel.self");
        if supplied.is_file() {
            return supplied;
        }
    }
    if let Some(k) = stored.iter().find(|k| k.fw == fw) {
        return k.path.clone();
    }
    panic!(
        "firmware {fw} (PUP {}): no installed entry stores a kernel for it. Install that \
         firmware, or place its lv2_kernel.self under $CELLGOV_DUMPS_DIR/lv2-census/{}/",
        row.pup_sha256, row.pup_sha256
    )
}

/// One census child: a kernel row's firmware, PUP, kernel file and
/// output directory.
struct Child {
    fw: String,
    pup_sha256: String,
    source: PathBuf,
    output: PathBuf,
}

/// One child per kernel row, in row order, each with its own output
/// directory under `output`.
fn children(
    kernels: &[KernelRow],
    firmware_by_pup: &BTreeMap<String, String>,
    stored: &[StoredKernel],
    output: &Path,
) -> Vec<Child> {
    kernels
        .iter()
        .map(|kernel| {
            let fw = firmware_by_pup
                .get(&kernel.pup_sha256)
                .unwrap_or_else(|| panic!("kernel row names no PUP: {}", kernel.pup_sha256));
            Child {
                fw: fw.clone(),
                pup_sha256: kernel.pup_sha256.clone(),
                source: kernel_for(kernel, fw, stored),
                output: output.join(&kernel.pup_sha256),
            }
        })
        .collect()
}

/// How many of `children` census children run at once: the
/// [`JOBS_ENV`] count when it is set, else half the host's threads
/// capped by free memory.
fn worker_count(children: usize) -> usize {
    let memory = BootSlots::new(JOBS_ENV, PER_CHILD_BYTES).limit();
    let limit = if std::env::var_os(JOBS_ENV).is_some() {
        memory
    } else {
        let half = std::thread::available_parallelism().map_or(1, |n| n.get() / 2);
        memory.min(half)
    };
    limit.min(children).max(1)
}

/// Runs `cellgov dev <command>` once for each child, at most
/// [`worker_count`] at a time.
///
/// # Panics
///
/// When any child fails. The message names every failed child, sorted
/// by firmware and PUP.
fn run_children(root: &Path, command: &str, children: &[Child]) {
    let next = AtomicUsize::new(0);
    let workers = worker_count(children.len());
    let mut failures: Vec<(String, String, String)> = std::thread::scope(|scope| {
        let handles: Vec<_> = (0..workers)
            .map(|_| {
                scope.spawn(|| {
                    let mut failed = Vec::new();
                    while let Some(child) = children.get(next.fetch_add(1, Ordering::Relaxed)) {
                        if let Some(detail) = run_child(root, command, child) {
                            failed.push((child.fw.clone(), child.pup_sha256.clone(), detail));
                        }
                    }
                    failed
                })
            })
            .collect();
        handles
            .into_iter()
            .flat_map(|handle| handle.join().expect("census worker panicked"))
            .collect()
    });
    failures.sort();
    let report: Vec<String> = failures
        .iter()
        .map(|(fw, pup, detail)| format!("{command} firmware {fw} ({pup}) failed: {detail}"))
        .collect();
    assert!(
        report.is_empty(),
        "{} of {} {command} children failed:\n{}",
        report.len(),
        children.len(),
        report.join("\n")
    );
}

/// The failure of one child's run, or `None` when it succeeds.
fn run_child(root: &Path, command: &str, child: &Child) -> Option<String> {
    let result = Command::new(env!("CARGO_BIN_EXE_cellgov"))
        .args(["dev", command])
        .arg(&child.source)
        .args(["--fw", &child.fw, "--pup-sha256", &child.pup_sha256])
        .arg("--output-dir")
        .arg(&child.output)
        .current_dir(root)
        .output();
    match result {
        Ok(out) if out.status.success() => None,
        Ok(out) => Some(format!(
            "from {} ({}):\n{}",
            child.source.display(),
            out.status,
            String::from_utf8_lossy(&out.stderr).trim_end()
        )),
        Err(error) => Some(format!("spawn from {}: {error}", child.source.display())),
    }
}

/// The rows of `spec`'s table in `dir`.
fn rows<T>(
    dir: &Path,
    spec: &'static TableSpec,
    parse: fn(&archive::Table) -> Result<Vec<T>, archive::ArchiveError>,
) -> Vec<T> {
    let path = dir.join(spec.file());
    archive::parse(spec, &read(&path))
        .and_then(|table| parse(&table))
        .unwrap_or_else(|e| panic!("parse {}: {e}", path.display()))
}

fn sha256_hex(bytes: &[u8]) -> String {
    Sha256(sha256_of(bytes)).to_hex()
}

/// Folds each child's `lv2-census` rows together, in `children` order,
/// as one shared output directory would hold them.
///
/// The result holds the merged rows and the text of each census file.
///
/// # Panics
///
/// When a fold refuses, naming the child's firmware and PUP.
fn merge_lv2_census(
    children: &[Child],
    pups: &[PupRow],
) -> (ExtractedRows, BTreeMap<String, String>) {
    let mut merged = ExtractedRows::default();
    let mut census = BTreeMap::new();
    for child in children {
        let named = |error: &dyn std::fmt::Display| {
            format!("fold firmware {} ({}): {error}", child.fw, child.pup_sha256)
        };
        let [kernel]: [KernelRow; 1] = rows(&child.output, &KERNEL, archive::kernel_rows)
            .try_into()
            .unwrap_or_else(|rows: Vec<KernelRow>| {
                panic!("{}", named(&format!("{} kernel rows, not 1", rows.len())))
            });
        let extraction = PupExtraction {
            kernel,
            stubs: rows(&child.output, &STUB, archive::stub_rows),
            subentries: rows(&child.output, &SUBENTRY, archive::subentry_rows),
            gates: rows(&child.output, &CAPABILITY_GATE, archive::gate_rows),
        };
        archive::merge_extraction(&mut merged, extraction, &child.fw, pups, false)
            .unwrap_or_else(|e| panic!("{}", named(&e)));
        let file = archive::census_file(&child.fw);
        let text = read(&child.output.join(&file));
        let write = archive::census_needs_write(
            census.get(&file).map(String::as_str),
            &text,
            &child.fw,
            false,
        )
        .unwrap_or_else(|e| panic!("{}", named(&e)));
        if write {
            census.insert(file, text);
        }
    }
    archive::validate_existing(&merged, pups, &sha256_hex).expect("validate the folded rows");
    (merged, census)
}

/// Folds each child's `hypercall-census` rows together, in `children`
/// order, as one shared output directory would hold them.
fn merge_hypercall_census(children: &[Child]) -> HypercallCensus {
    let mut merged = HypercallCensus::default();
    for child in children {
        merged.replace_pup(
            &child.pup_sha256,
            HypercallCensus {
                sites: rows(
                    &child.output,
                    &HYPERCALL_SITE,
                    lv1_archive::hypercall_site_rows,
                ),
                unresolved: rows(
                    &child.output,
                    &HYPERCALL_UNRESOLVED,
                    lv1_archive::hypercall_unresolved_rows,
                ),
            },
        );
    }
    merged
}

#[test]
fn firmware_reextracts_byte_identical_census_rows() {
    let root = workspace_root();
    let committed = root.join("docs/reference/lv2");
    let pup_table = archive::parse(&PUP, &read(&committed.join(PUP.file())))
        .expect("parse committed PUP table");
    let pups = archive::pup_rows(&pup_table);
    let firmware_by_pup: BTreeMap<String, String> = pups
        .iter()
        .map(|row| (row.pup_sha256.clone(), row.fw.clone()))
        .collect();
    let kernel_table = archive::parse(&KERNEL, &read(&committed.join(KERNEL.file())))
        .expect("parse committed kernel table");
    let kernels = archive::kernel_rows(&kernel_table).expect("read committed kernel rows");
    let stored = stored_kernels(root);
    let output = scratch_labeled("lv2_census_firmware");
    let children = children(&kernels, &firmware_by_pup, &stored, output.as_ref());

    run_children(root, "lv2-census", &children);
    let (merged, census) = merge_lv2_census(&children, &pups);

    // Name the firmware of every row that moved before comparing whole
    // files, which says only that something did.
    let extracted: BTreeMap<&str, &KernelRow> = merged
        .kernels
        .iter()
        .map(|row| (row.pup_sha256.as_str(), row))
        .collect();
    let moved: Vec<String> = kernels
        .iter()
        .filter(|row| extracted.get(row.pup_sha256.as_str()) != Some(row))
        .map(|row| {
            format!(
                "firmware {} (PUP {})",
                firmware_by_pup[&row.pup_sha256], row.pup_sha256
            )
        })
        .collect();
    assert!(
        moved.is_empty(),
        "kernel.tsv rows that did not re-extract byte-identically: {moved:?}"
    );

    for (file, rendered) in [
        (KERNEL.file(), archive::kernel_tsv(&merged.kernels)),
        (STUB.file(), archive::stub_tsv(&merged.stubs)),
        (SUBENTRY.file(), archive::subentry_tsv(&merged.subentries)),
        (CAPABILITY_GATE.file(), archive::gate_tsv(&merged.gates)),
    ] {
        let rendered = rendered.unwrap_or_else(|e| panic!("render {file}: {e}"));
        assert_eq!(
            rendered,
            read(&committed.join(&file)),
            "{file} changed during firmware re-extraction"
        );
    }
    let census_files: Vec<String> = children
        .iter()
        .map(|child| archive::census_file(&child.fw))
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    assert_eq!(
        census.keys().cloned().collect::<Vec<_>>(),
        census_files,
        "the census files the children wrote"
    );
    for (file, text) in &census {
        assert_eq!(
            text,
            &read(&committed.join(file)),
            "{file} changed during firmware re-extraction"
        );
    }

    let first = children.first().expect("kernel.tsv holds a row");
    let populated = Child {
        fw: first.fw.clone(),
        pup_sha256: first.pup_sha256.clone(),
        source: first.source.clone(),
        output: output.as_ref().join("populated"),
    };
    let files = [
        KERNEL.file(),
        STUB.file(),
        SUBENTRY.file(),
        CAPABILITY_GATE.file(),
        archive::census_file(&populated.fw),
    ];
    for file in &files {
        let to = populated.output.join(file);
        let parent = to.parent().expect("a table file has a parent directory");
        std::fs::create_dir_all(parent)
            .unwrap_or_else(|e| panic!("create {}: {e}", parent.display()));
        std::fs::copy(committed.join(file), &to)
            .unwrap_or_else(|e| panic!("copy {file} to {}: {e}", to.display()));
    }
    run_children(root, "lv2-census", std::slice::from_ref(&populated));
    for file in &files {
        assert_eq!(
            read(&populated.output.join(file)),
            read(&committed.join(file)),
            "{file} changed when firmware {} folded into a copy of the committed archive",
            populated.fw
        );
    }
}

/// With `CELLGOV_REGENERATE=1` set, the test writes the re-extracted
/// tables over the committed ones and compares nothing.
#[test]
fn firmware_reextracts_byte_identical_hypercall_rows() {
    let root = workspace_root();
    let lv2 = root.join("docs/reference/lv2");
    let committed = root.join("docs/reference/lv1");
    let pup_table =
        archive::parse(&PUP, &read(&lv2.join(PUP.file()))).expect("parse committed PUP table");
    let firmware_by_pup: BTreeMap<String, String> = archive::pup_rows(&pup_table)
        .into_iter()
        .map(|row| (row.pup_sha256, row.fw))
        .collect();
    let kernel_table = archive::parse(&KERNEL, &read(&lv2.join(KERNEL.file())))
        .expect("parse committed kernel table");
    let kernels = archive::kernel_rows(&kernel_table).expect("read committed kernel rows");
    let stored = stored_kernels(root);
    let output = scratch_labeled("hypercall_census_firmware");
    let children = children(&kernels, &firmware_by_pup, &stored, output.as_ref());

    run_children(root, "hypercall-census", &children);
    let merged = merge_hypercall_census(&children);

    let regenerate = std::env::var_os("CELLGOV_REGENERATE").is_some_and(|v| v == "1");
    for (file, rendered) in [
        (
            HYPERCALL_SITE.file(),
            lv1_archive::hypercall_site_tsv(&merged.sites),
        ),
        (
            HYPERCALL_UNRESOLVED.file(),
            lv1_archive::hypercall_unresolved_tsv(&merged.unresolved),
        ),
    ] {
        let extracted = rendered.unwrap_or_else(|e| panic!("render {file}: {e}"));
        if regenerate {
            std::fs::write(committed.join(&file), &extracted)
                .unwrap_or_else(|e| panic!("write {file}: {e}"));
            continue;
        }
        assert_eq!(
            extracted,
            read(&committed.join(&file)),
            "{file} changed during firmware re-extraction; regenerate with:\n  \
             {HYPERCALL_REGENERATE}"
        );
    }
}
