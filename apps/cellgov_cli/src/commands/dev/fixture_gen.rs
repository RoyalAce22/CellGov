//! `cellgov dev fixture-gen` -- regenerate the cross-runner triple
//! (`compare_report.txt`, `REPRODUCTION.md`,
//! `cross_runner_summary.json`) from two observations plus a title
//! manifest.

use std::path::{Path, PathBuf};

use cellgov_boot::classifier_context::{build_classifier_context, classify_all};
use cellgov_compare::{
    summarize, BootOverrides, ByteParity, Convergence, CrossRunnerSummary, Observation,
    ObservationCompareResult, ObservedOutcome, RunIdentity, UnclassifiedRun,
};
use cellgov_fuzz::spu_reference::to_hex;

use crate::cli::exit::{CommandError, CommandExitCode};
use crate::cli::exit_codes;
use crate::cli::parse::{Globals, GlobalsRead, Reads, ReadsGlobals};
use crate::cli::reference::Examples;
use crate::cli::self_load::{load_file, load_ppu_image_with_title};
use crate::cli::template::apply_subs;
use crate::commands::boot::BootSelection;
use crate::composition::BootComposition;
use cellgov_boot::manifest::{CellKey, TitleManifest};

const COMPARE_REPORT_TEMPLATE: &str =
    include_str!("../../../../../crates/cellgov_compare/templates/compare_report.txt.template");
const REPRODUCTION_TEMPLATE: &str = include_str!("templates/REPRODUCTION.md.template");

/// Max run length for inline `<hex> vs <hex>` byte listing in the
/// report. Longer runs render as head + tail + count.
const INLINE_BYTE_LIMIT: u64 = 16;

/// Path components between the workspace root and a cell's committed
/// fixture directory, `tests/fixtures/<id>/cross_runner/fw-<ver>/<game-ver>`.
const COMMITTED_CELL_DEPTH: usize = 6;

const CONTENT_ID_DEPTH: usize = 3;

pub(super) const EXAMPLES: Examples = Examples {
    path: "dev fixture-gen",
    lines: &[
        "cellgov dev fixture-gen --manifest title_manifests/NPUA80001.toml --cellgov cellgov.json \
         --rpcs3 rpcs3.json --fw 4.93 --game-ver base",
    ],
};

/// `cellgov dev fixture-gen`
#[derive(Debug, clap::Args)]
pub(crate) struct FixtureGenArgs {
    /// The title manifest the fixture is generated for.
    #[arg(long, value_name = "PATH")]
    pub manifest: PathBuf,
    /// CellGov's observation JSON.
    #[arg(long, value_name = "PATH")]
    pub cellgov: String,
    /// The other runner's observation JSON.
    #[arg(long, value_name = "PATH")]
    pub rpcs3: String,
    /// Fixture tree the cell's directory is created under.
    #[arg(long, value_name = "DIR")]
    pub fixtures_dir: Option<PathBuf>,
    /// Write the fixture even when the two observations disagree.
    #[arg(long)]
    pub allow_divergence: bool,
    #[command(flatten)]
    pub selection: BootSelection,
}

impl ReadsGlobals for FixtureGenArgs {
    fn globals_read(&self) -> GlobalsRead {
        GlobalsRead {
            vfs_root: Reads::Yes,
            format: Reads::No,
            quiet: Reads::No,
            verbose: Reads::No,
            force_ansi: Reads::No,
        }
    }
}

pub(super) fn run(
    args: &FixtureGenArgs,
    globals: &Globals,
) -> Result<CommandExitCode, CommandError> {
    let cellgov_path = args.cellgov.clone();
    let rpcs3_path = args.rpcs3.clone();
    let allow_divergence = args.allow_divergence;

    let FixtureInputs {
        manifest,
        vfs_root,
        composition,
        cell,
        fixtures,
        out_dir,
        eboot_bytes,
    } = resolve_fixture_inputs(args, globals.vfs_root.as_deref())?;

    let cellgov = load_observation(&cellgov_path)?;
    if let Some(refusal) = overridden_capture_refusal(&cellgov_path, &cellgov.identity.overrides) {
        return Err(CommandError::failed(refusal));
    }
    if let Some(refusal) =
        capture_identity_refusal(&cellgov_path, &cellgov.identity, &composition.identity)
    {
        return Err(CommandError::failed(refusal));
    }
    let rpcs3 = load_observation(&rpcs3_path)?;

    refuse_empty_regions(
        &cellgov,
        &cellgov_path,
        "CellGov",
        "Re-capture via `boot run --save-observation`.",
    )?;
    refuse_empty_regions(
        &rpcs3,
        &rpcs3_path,
        "RPCS3",
        "Re-capture per REPRODUCTION.md, or pass --outcome timeout to the bridge if the \
         RPCS3 run was actually capped.",
    )?;

    // The other runner's installation may have changed since the capture.
    let rpcs3_firmware = rpcs3.runner_firmware.clone().ok_or_else(|| {
        CommandError::failed(format!(
            "fixture-gen: {rpcs3_path} names no runner firmware, so nothing says which \
             library produced it. Re-convert the dump with `rpcs3_to_observation \
             --rpcs3-dir <dir>`"
        ))
    })?;

    let result = cellgov_compare::compare_observations(&cellgov, &rpcs3);
    let ctx = build_classifier_context(&eboot_bytes, &cellgov).map_err(|error| {
        CommandError::failed(format!("fixture-gen: build classifier context: {error}"))
    })?;
    let classes = classify_all(&result, &cellgov, &rpcs3, &ctx);
    let summary = summarize(&result, &classes)
        .with_firmware(composition.identity.clone(), rpcs3_firmware)
        .map_err(|error| CommandError::failed(format!("fixture-gen: {error}")))?;
    // The overlay is operator-local, so the committed fixture omits its count.
    let oracle_gap = oracle_gap_count(&vfs_root, &fixtures, &manifest.content_id, &cell)
        .map_err(|error| CommandError::failed(format!("fixture-gen: {error}")))?;

    std::fs::create_dir_all(&out_dir).map_err(|error| {
        CommandError::failed(format!(
            "fixture-gen: create_dir_all {}: {e}",
            out_dir.display(),
            e = error,
        ))
    })?;

    write_compare_report(&out_dir, &result, &summary, &cellgov, &rpcs3)
        .map_err(|error| CommandError::failed(format!("fixture-gen: {error}")))?;
    write_reproduction(&out_dir, &manifest, &cell)
        .map_err(|error| CommandError::failed(format!("fixture-gen: {error}")))?;
    write_summary_json(&out_dir, &summary)
        .map_err(|error| CommandError::failed(format!("fixture-gen: {error}")))?;

    let (conv_str, parity_str) = summary.display_matrix_columns();
    println!(
        "fixture-gen: wrote cross-runner triple to {}: convergence={}, byte-parity={}",
        out_dir.display(),
        conv_str,
        parity_str,
    );
    if let Some(count) = oracle_gap {
        println!(
            "fixture-gen: {count} of this cell's unsupported syscalls fall in the local oracle \
             gap (not written to the fixture)"
        );
    }

    if let Convergence::No { reason } = &summary.convergence {
        if allow_divergence {
            eprintln!(
                "fixture-gen: convergence failed ({reason}); --allow-divergence accepted, fixture committed to document the divergence"
            );
        } else {
            eprintln!(
                "fixture-gen: convergence failed ({reason}); pass --allow-divergence to commit a fixture documenting this state"
            );
            return Ok(CommandExitCode::new(exit_codes::FAILED));
        }
    }
    Ok(CommandExitCode::SUCCESS)
}

/// Errors `dev fixture-gen` raises before the report writers.
#[derive(Debug, thiserror::Error)]
pub(crate) enum FixtureGenError {
    #[error("{context}: {source}")]
    Io {
        context: String,
        #[source]
        source: std::io::Error,
    },
    #[error("serialize summary: {source}")]
    Serialize {
        #[source]
        source: serde_json::Error,
    },
}

/// Refuses a CellGov capture taken under a boot override.
/// The fixture takes its identity from a composition without overrides, so it would
/// record the overridden run as a clean one.
fn overridden_capture_refusal(path: &str, overrides: &BootOverrides) -> Option<String> {
    if overrides.is_empty() {
        return None;
    }
    Some(format!(
        "fixture-gen: {path} was captured under boot override(s) {}; a committed \
         cross-runner result names the configuration its cell records, which applies none. \
         Re-capture with `boot run --save-observation` and no override flag",
        overrides.names().join(" ")
    ))
}

/// An absent half remains compatible with observations written before store versioning.
fn capture_identity_refusal(
    path: &str,
    captured: &RunIdentity,
    composed: &RunIdentity,
) -> Option<String> {
    if captured.firmware.is_some() && captured.firmware != composed.firmware {
        return Some(format!(
            "fixture-gen: {path} names a firmware identity that differs from the selected cell; \
             re-capture it with the same --fw selection used for this fixture"
        ));
    }
    if captured.game.is_some() && captured.game != composed.game {
        return Some(format!(
            "fixture-gen: {path} names a game identity that differs from the selected cell; \
             re-capture it with the same title and --game-ver selection used for this fixture"
        ));
    }
    None
}

struct FixtureInputs {
    manifest: TitleManifest,
    vfs_root: PathBuf,
    composition: BootComposition,
    cell: CellKey,
    fixtures: PathBuf,
    out_dir: PathBuf,
    eboot_bytes: Vec<u8>,
}

/// Resolves the cell and the EBOOT that the classifier reads.
/// Prints a warning if `--fixtures-dir` names a tree other than the committed one.
fn resolve_fixture_inputs(
    args: &FixtureGenArgs,
    vfs_flag: Option<&Path>,
) -> Result<FixtureInputs, CommandError> {
    let manifest = TitleManifest::load_from_path(&args.manifest)
        .map_err(|error| CommandError::failed(format!("fixture-gen: load manifest: {error}")))?;
    let vfs_root = crate::cli::title::resolve_ps3_vfs_root(vfs_flag)?;
    // Use the boot resolver so the fixture and boot run select the same EBOOT.
    let composition = crate::cli::boot_cmd::resolve_composition(
        &args.selection,
        &vfs_root,
        &manifest,
        BootOverrides::default(),
    )?;
    let cell = cellgov_boot::compose::composed_cell(&composition).ok_or_else(|| {
        CommandError::failed(format!(
            "fixture-gen: {} composed no cell: a cross-runner result is filed under \
             (content id, firmware, game version), and this composition names none. An \
             unmanaged or absent firmware carries no version, a title the store does not \
             hold has no game-version axis, and an executable named by an absolute path \
             belongs to no firmware entry",
            manifest.name()
        ))
    })?;
    let fixtures = args
        .fixtures_dir
        .clone()
        .unwrap_or_else(|| PathBuf::from(crate::paths::DEFAULT_FIXTURES_DIR));
    let out_dir = crate::paths::cell_cross_runner_dir_in(&fixtures, &manifest.content_id, &cell);
    if !is_committed_tree(&fixtures) {
        eprintln!(
            "fixture-gen: --fixtures-dir {} is not the committed tree {}; REPRODUCTION.md's \
             links to the workspace root count the levels of the committed tree, so they \
             will not resolve from here",
            fixtures.display(),
            crate::paths::DEFAULT_FIXTURES_DIR,
        );
    }
    let eboot_path = manifest
        .resolve_eboot_in(&composition.eboot_dirs)
        .map_err(|error| CommandError::failed(format!("fixture-gen: resolve EBOOT: {error}")))?;
    let eboot_path = eboot_path.to_str().ok_or_else(|| {
        CommandError::failed(format!(
            "fixture-gen: EBOOT path {} has invalid UTF-8",
            eboot_path.display()
        ))
    })?;
    let eboot_bytes = load_ppu_image_with_title(eboot_path, &manifest, &vfs_root)?.elf_data;
    Ok(FixtureInputs {
        manifest,
        vfs_root,
        composition,
        cell,
        fixtures,
        out_dir,
        eboot_bytes,
    })
}

fn load_observation(path: &str) -> Result<Observation, CommandError> {
    let bytes = load_file(path)?;
    serde_json::from_slice(&bytes)
        .map_err(|error| CommandError::failed(format!("fixture-gen: parse {path}: {error}")))
}

/// A non-timeout observation needs memory regions for a valid comparison.
fn refuse_empty_regions(
    obs: &Observation,
    path: &str,
    runner_label: &str,
    remedy: &str,
) -> Result<(), CommandError> {
    if obs.memory_regions.is_empty() && !matches!(obs.outcome, ObservedOutcome::Timeout) {
        return Err(CommandError::failed(format!(
            "fixture-gen: {runner_label} observation at {path} has zero memory regions but \
             reports outcome={}; the dump is incomplete. {remedy}",
            obs.outcome,
        )));
    }
    Ok(())
}

/// How many of the cell's unsupported syscalls the oracle's dispatch
/// table also leaves unbound, or `None` when the overlay or the cell's
/// anchor is absent.
///
/// # Errors
///
/// An overlay that is present but unreadable or malformed, naming the
/// file and, for a malformed one, the row; or an anchor that is present
/// but unreadable or not a boot summary, naming the file.
fn oracle_gap_count(
    vfs_root: &Path,
    fixtures: &Path,
    content_id: &str,
    cell: &CellKey,
) -> Result<Option<u64>, String> {
    let overlay = crate::commands::dev::oracle_gap::overlay_path(vfs_root);
    let gap = match std::fs::read_to_string(&overlay) {
        Ok(gap) => gap,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => {
            return Err(format!(
                "read oracle-gap overlay {}: {error}",
                overlay.display()
            ))
        }
    };
    let ordinals = cellgov_lv2_archive::parse_overlay(&gap)
        .map_err(|error| format!("oracle-gap overlay {}: {error}", overlay.display()))?;
    let anchor = crate::paths::boot_anchor_path_in(fixtures, content_id, cell);
    let text = match std::fs::read_to_string(&anchor) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(format!("read boot anchor {}: {error}", anchor.display())),
    };
    let summary: cellgov_compare::BootSummary = serde_json::from_str(&text)
        .map_err(|error| format!("parse boot anchor {}: {error}", anchor.display()))?;
    Ok(Some(
        summary
            .unsupported_syscalls
            .keys()
            .filter(|ordinal| ordinals.contains(ordinal))
            .count() as u64,
    ))
}

fn write_compare_report(
    out_dir: &Path,
    _result: &ObservationCompareResult,
    summary: &CrossRunnerSummary,
    cellgov: &Observation,
    rpcs3: &Observation,
) -> Result<(), FixtureGenError> {
    let (conv_str, parity_str) = summary.display_matrix_columns();
    let body = apply_subs(
        COMPARE_REPORT_TEMPLATE,
        &[
            ("convergence_line", &conv_str),
            ("byte_parity_line", &parity_str),
            (
                "summary_section",
                &render_summary_section(summary, cellgov, rpcs3),
            ),
        ],
    );
    let path = out_dir.join("compare_report.txt");
    std::fs::write(&path, body).map_err(|e| FixtureGenError::Io {
        context: format!("write {}", path.display()),
        source: e,
    })
}

fn render_summary_section(
    summary: &CrossRunnerSummary,
    cellgov: &Observation,
    rpcs3: &Observation,
) -> String {
    let mut out = String::new();
    match &summary.byte_parity {
        ByteParity::Equivalent => {
            out.push_str("Byte-identical: 0 divergent bytes.\n");
            render_summary_tail(&mut out, summary);
        }
        ByteParity::NonSemantic { bytes } => {
            out.push_str(&format!("Total non-semantic bytes: {bytes}\n"));
            render_summary_tail(&mut out, summary);
        }
        ByteParity::Pending {
            non_semantic_bytes,
            identity_bytes,
            unclassified_bytes,
        } => {
            out.push_str(&format!(
                "Classified non-semantic bytes: {non_semantic_bytes}\n"
            ));
            if *identity_bytes != 0 {
                out.push_str(&format!("Console-identity bytes: {identity_bytes}\n"));
            }
            out.push_str(&format!(
                "Pending bytes: {unclassified_bytes} across {} run(s)\n",
                summary.unclassified_runs.len(),
            ));
            render_summary_tail(&mut out, summary);
            out.push_str("\nUnclassified runs:\n");
            for run in &summary.unclassified_runs {
                out.push_str(&render_unclassified_run(run, cellgov, rpcs3));
            }
        }
        ByteParity::Diverge { reason } => {
            out.push_str(&format!(
                "Byte parity is undefined: runners did not converge ({reason}).\n"
            ));
            out.push_str(
                "Refresh the observation pair at a shared deterministic checkpoint before \
                 byte-level analysis becomes meaningful.\n",
            );
        }
    }
    out
}

fn render_summary_tail(out: &mut String, summary: &CrossRunnerSummary) {
    if !summary.per_class_bytes.is_empty() {
        out.push_str("Per-class breakdown:\n");
        for (class, bytes) in &summary.per_class_bytes {
            out.push_str(&format!("  {class}: {bytes} bytes\n"));
        }
    }
    if let Some((cls, ident, off)) = &summary.lowest_offset_class {
        out.push_str(&format!(
            "Lowest-offset divergence: {cls} in region {}@0x{:x} at offset 0x{off:x}\n",
            ident.name, ident.addr,
        ));
    }
}

/// One line per unclassified run, locator `<region>@0x<offset>+<length>`
/// followed by inline bytes (short runs) or head + tail + count.
fn render_unclassified_run(
    run: &UnclassifiedRun,
    cellgov: &Observation,
    rpcs3: &Observation,
) -> String {
    let cellgov_bytes = region_slice(cellgov, &run.region_name, run.offset, run.length);
    let rpcs3_bytes = region_slice(rpcs3, &run.region_name, run.offset, run.length);
    match (cellgov_bytes, rpcs3_bytes) {
        (Some(a), Some(b)) if run.length <= INLINE_BYTE_LIMIT => {
            format!(
                "  {}@0x{:x}+{}: cellgov={} rpcs3={}\n",
                run.region_name,
                run.offset,
                run.length,
                to_hex(&a),
                to_hex(&b),
            )
        }
        (Some(a), Some(b)) => {
            let head = 8.min(a.len());
            let tail_start = a.len().saturating_sub(8);
            let a_head = to_hex(&a[..head]);
            let a_tail = to_hex(&a[tail_start..]);
            let b_head = to_hex(&b[..head]);
            let b_tail = to_hex(&b[tail_start..]);
            format!(
                "  {}@0x{:x}+{}: cellgov={}..{} rpcs3={}..{} ({} bytes)\n",
                run.region_name, run.offset, run.length, a_head, a_tail, b_head, b_tail, run.length,
            )
        }
        (Some(_), None) => format!(
            "  {}@0x{:x}+{}: (region missing in rpcs3 observation)\n",
            run.region_name, run.offset, run.length,
        ),
        (None, Some(_)) => format!(
            "  {}@0x{:x}+{}: (region missing in cellgov observation)\n",
            run.region_name, run.offset, run.length,
        ),
        (None, None) => format!(
            "  {}@0x{:x}+{}: (region missing in both observations)\n",
            run.region_name, run.offset, run.length,
        ),
    }
}

fn region_slice(obs: &Observation, region: &str, offset: u64, length: u64) -> Option<Vec<u8>> {
    let r = obs.memory_regions.iter().find(|r| r.name == region)?;
    let off = usize::try_from(offset).ok()?;
    let len = usize::try_from(length).ok()?;
    let end = off.checked_add(len)?;
    if end > r.data.len() {
        return None;
    }
    Some(r.data[off..end].to_vec())
}

/// Checks whether `fixtures` names the tree that the reproduction links assume.
fn is_committed_tree(fixtures: &Path) -> bool {
    fixtures == Path::new(crate::paths::DEFAULT_FIXTURES_DIR)
        || fixtures == crate::paths::fixtures_dir(&crate::paths::workspace_root()).as_path()
}

/// Returns path prefixes for links to the workspace root and the observation directory.
/// The workspace link assumes the committed tree.
/// The observation link works under any `--fixtures-dir`.
fn relative_prefixes(cell: &CellKey) -> (String, String) {
    let depth = if cell.game_ver.is_some() {
        COMMITTED_CELL_DEPTH
    } else {
        COMMITTED_CELL_DEPTH - 1
    };
    ("../".repeat(depth), "../".repeat(depth - CONTENT_ID_DEPTH))
}

fn selection_flags(cell: &CellKey) -> String {
    match &cell.game_ver {
        Some(v) => format!("--fw {} --game-ver {v}", cell.fw),
        None => format!("--fw {}", cell.fw),
    }
}

fn reproduction_body(
    content_id: &str,
    display_name: &str,
    checkpoint_kind: &str,
    cell: &CellKey,
) -> String {
    let (repo_root_rel, observation_dir) = relative_prefixes(cell);
    let cell_dir = match &cell.game_ver {
        Some(v) => format!("fw-{}/{v}", cell.fw),
        None => format!("fw-{}", cell.fw),
    };
    apply_subs(
        REPRODUCTION_TEMPLATE,
        &[
            ("content_id", content_id),
            ("display_name", display_name),
            ("checkpoint_kind", checkpoint_kind),
            ("cell_label", &cell.label()),
            ("cell_dir", &cell_dir),
            ("selection_flags", &selection_flags(cell)),
            ("repo_root_rel", &repo_root_rel),
            ("observation_dir", &observation_dir),
        ],
    )
}

fn write_reproduction(
    out_dir: &Path,
    manifest: &TitleManifest,
    cell: &CellKey,
) -> Result<(), FixtureGenError> {
    let checkpoint_kind = manifest.checkpoint_trigger().as_cli_str();
    let body = reproduction_body(
        &manifest.content_id,
        manifest.display_name(),
        &checkpoint_kind,
        cell,
    );
    let path = out_dir.join("REPRODUCTION.md");
    std::fs::write(&path, body).map_err(|e| FixtureGenError::Io {
        context: format!("write {}", path.display()),
        source: e,
    })
}

fn write_summary_json(out_dir: &Path, summary: &CrossRunnerSummary) -> Result<(), FixtureGenError> {
    let mut body = serde_json::to_string_pretty(summary)
        .map_err(|e| FixtureGenError::Serialize { source: e })?;
    body.push('\n');
    let path = out_dir.join(crate::paths::CROSS_RUNNER_SUMMARY_FILE);
    std::fs::write(&path, body).map_err(|e| FixtureGenError::Io {
        context: format!("write {}", path.display()),
        source: e,
    })
}

#[cfg(test)]
#[path = "tests/fixture_gen_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "tests/fixture_gen_cell_tests.rs"]
mod cell_tests;

#[cfg(test)]
#[path = "tests/fixture_gen_override_tests.rs"]
mod override_tests;

#[cfg(test)]
#[path = "tests/fixture_gen_identity_tests.rs"]
mod identity_tests;
