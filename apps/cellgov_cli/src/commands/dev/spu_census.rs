//! `dev spu-census`: the SPU instruction words of installed titles,
//! counted by opcode-map row and decoder class.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use cellgov_boot::manifest::TitleManifest;
use cellgov_install::store::StoreInventory;
use cellgov_spu::census::SpuCensus;
use cellgov_spu::disasm::SpuWordClass;

use crate::boot_log::{mask_of_process, Mask};
use crate::cli::exit::{CommandError, CommandExitCode};
use crate::cli::keys::install_root_of;
use crate::cli::parse::{Globals, GlobalsRead, OutputFormat, Reads, ReadsGlobals};
use crate::cli::reference::Examples;
use crate::cli::self_load::SCE_INPUT_USAGE_NOTE;
use crate::commands::dev::title_census_scope::TitleCensusScope;
use crate::title_images::{census_inputs, read_image, title_files};

/// What `dev spu-census` reads and counts.
const NOTE: &str = "Scope:
  Every installed version of each title: the base tree and each update
  tree. Each ELF, SELF or SPRX file in them is read; a SELF this build
  cannot decrypt is listed as skipped. Each SPU ELF found in them is
  counted once, however many files hold it: the words of its executable
  PT_LOAD segments. A title that ships inside the firmware is skipped.";

pub(super) const EXAMPLES: Examples = Examples {
    path: "dev spu-census",
    lines: &[
        "cellgov dev spu-census --all",
        "cellgov dev spu-census --title flow --format json",
    ],
};

/// `cellgov dev spu-census`
#[derive(Debug, clap::Args)]
#[command(after_help = format!("{NOTE}

{SCE_INPUT_USAGE_NOTE}"))]
pub(crate) struct SpuCensusArgs {
    #[command(flatten)]
    pub scope: TitleCensusScope,
}

impl ReadsGlobals for SpuCensusArgs {
    fn globals_read(&self) -> GlobalsRead {
        GlobalsRead {
            vfs_root: Reads::Yes,
            format: Reads::Yes,
            quiet: Reads::No,
            verbose: Reads::No,
            force_ansi: Reads::No,
        }
    }
}

const CLASSES: [SpuWordClass; 4] = [
    SpuWordClass::Implemented,
    SpuWordClass::NotImplemented,
    SpuWordClass::AbsentOnCbe,
    SpuWordClass::Unassigned,
];

struct TitleReport {
    name: String,
    /// Why nothing of the title was read, if nothing was.
    skipped: Option<String>,
    /// ELF and SELF files read.
    files: usize,
    /// SPU images first found in this title.
    images: usize,
    /// Instruction words from the SPU images that the census first finds in this title.
    words: u64,
    /// Files that could not be read, and why.
    unreadable: Vec<(PathBuf, String)>,
}

pub(super) fn run(
    args: &SpuCensusArgs,
    globals: &Globals,
) -> Result<CommandExitCode, CommandError> {
    let inputs = census_inputs(&args.scope, globals.vfs_root.as_deref(), "spu-census")?;
    let mut seen = BTreeSet::new();
    let mut total = SpuCensus::new();
    let mut reports = Vec::new();
    for title in &inputs.titles {
        reports.push(census_title(
            title,
            &inputs.inventory,
            &inputs.vfs_root,
            &mut seen,
            &mut total,
        ));
    }
    match globals.format {
        OutputFormat::Human => print_human(&reports, &total, seen.len()),
        OutputFormat::Json => print_json(&reports, &total, seen.len(), &inputs.vfs_root)?,
    }
    Ok(CommandExitCode::SUCCESS)
}

/// Count the SPU images of one title that no earlier title held.
fn census_title(
    title: &TitleManifest,
    inventory: &StoreInventory,
    vfs_root: &Path,
    seen: &mut BTreeSet<u64>,
    total: &mut SpuCensus,
) -> TitleReport {
    let mut report = TitleReport {
        name: title.name().to_string(),
        skipped: None,
        files: 0,
        images: 0,
        words: 0,
        unreadable: Vec::new(),
    };
    let found = match title_files(title, inventory, vfs_root) {
        Ok(found) => found,
        Err(reason) => {
            report.skipped = Some(reason.to_string());
            return report;
        }
    };
    report.unreadable = found.unreadable;
    for path in found.files {
        let bytes = match read_image(&path, vfs_root) {
            Ok(Some(bytes)) => bytes,
            Ok(None) => continue,
            Err(reason) => {
                report.unreadable.push((path, reason.to_string()));
                continue;
            }
        };
        report.files += 1;
        let (images, words) = total.add_new_images(&bytes, seen);
        report.images += images;
        report.words += words;
    }
    report
}

fn percent(part: u64, whole: u64) -> f64 {
    if whole == 0 {
        0.0
    } else {
        part as f64 * 100.0 / whole as f64
    }
}

fn print_human(reports: &[TitleReport], total: &SpuCensus, images: usize) {
    for report in reports {
        match &report.skipped {
            Some(reason) => println!("title {}: skipped -- {reason}", report.name),
            None => println!(
                "title {}: {} file(s) read, {} new SPU image(s), {} code word(s)",
                report.name, report.files, report.images, report.words
            ),
        }
        for (path, reason) in &report.unreadable {
            println!("  unread: {} -- {reason}", path.display());
        }
    }
    let words = total.words();
    println!("spu-census: {images} SPU image(s), {words} code word(s)");
    for class in CLASSES {
        let n = total.words_in(class);
        println!(
            "  {:<16} {n:>10}  {:>6.2}%",
            class.label(),
            percent(n, words)
        );
    }
    println!("per mnemonic:");
    for row in total.rows() {
        println!(
            "  {:<10} {:<16} {:>10}",
            row.row.mnemonic,
            row.class.label(),
            row.words
        );
    }
}

/// `path` as the document holds it, with the directories of the host hidden.
///
/// If `path` starts with one of `roots`, the text keeps each name below it.
/// The mask alone keeps only the last name of a path that it does not know,
/// so two unread files could have the same text.
fn unread_path(mask: &Mask, roots: [&Path; 2], path: &Path) -> String {
    let below = |root| Some((root, path.strip_prefix(root).ok()?));
    let Some((root, below)) = roots.into_iter().find_map(below) else {
        return mask.host_path(&path.display().to_string());
    };
    // A VFS root can end in `..`, and the mask does not follow a `..` below a
    // directory that it knows. On Windows, this form has no `..` parts.
    let full = root
        .is_absolute()
        .then(|| std::path::absolute(root).ok())
        .flatten();
    let root = full.as_deref().unwrap_or(root).display().to_string();
    let names: Vec<_> = below.iter().map(|name| name.to_string_lossy()).collect();
    format!(
        "{}/{}",
        mask.host_path(&root).trim_end_matches('/'),
        mask.host_path(&names.join("/"))
    )
}

fn print_json(
    reports: &[TitleReport],
    total: &SpuCensus,
    images: usize,
    vfs_root: &Path,
) -> Result<(), CommandError> {
    let store = install_root_of(vfs_root);
    let mask = mask_of_process(&store);
    // For a VFS root such as `..`, the store is `../..`, and a title with no
    // install record has a path that starts only with the VFS root.
    let roots = [store.as_path(), vfs_root];
    let titles: Vec<serde_json::Value> = reports
        .iter()
        .map(|report| {
            serde_json::json!({
                "title": report.name,
                "skipped": report.skipped,
                "files": report.files,
                "images": report.images,
                "words": report.words,
                "unread": report.unreadable.iter().map(|(path, reason)| serde_json::json!({
                    "path": unread_path(&mask, roots, path),
                    "reason": mask.line(reason),
                })).collect::<Vec<_>>(),
            })
        })
        .collect();
    let classes: serde_json::Map<String, serde_json::Value> = CLASSES
        .iter()
        .map(|&class| (class.label().to_string(), total.words_in(class).into()))
        .collect();
    let mnemonics: Vec<serde_json::Value> = total
        .rows()
        .map(|row| {
            serde_json::json!({
                "mnemonic": row.row.mnemonic,
                "class": row.class.label(),
                "words": row.words,
            })
        })
        .collect();
    let doc = serde_json::json!({
        "titles": titles,
        "images": images,
        "words": total.words(),
        "classes": classes,
        "mnemonics": mnemonics,
    });
    let text = serde_json::to_string_pretty(&doc)
        .map_err(|error| CommandError::failed(format!("spu-census: json: {error}")))?;
    println!("{text}");
    Ok(())
}

#[cfg(test)]
#[path = "tests/spu_census_tests.rs"]
mod tests;
