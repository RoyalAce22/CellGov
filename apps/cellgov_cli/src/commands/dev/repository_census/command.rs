//! Replaces one PUP's `repository_read.tsv` rows with reads from the kernel
//! that `kernel.tsv` names for the PUP.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use cellgov_boot::kernel::{
    program_paths, run_kernel_narrated, CacheVolume, DiskVolume, DiskVolumeError, FlashVolume,
    FlashVolumeError, KernelRun, KernelRunError, KernelRunStop, KernelServices,
    SegmentServiceUnavailable, SelfSegmentService,
};
use cellgov_diag::{Gap, System};
use cellgov_install::firmware_verify::{load_manifest, FirmwareVerifyError};
use cellgov_install::manifest::Sha256;
use cellgov_lv1::{
    HypercallRefusal, MissingSectors, RefusedSegment, SegmentRefusal, SegmentRequest,
};
use cellgov_lv1_archive::{self as lv1_archive, RepositoryReadRow, REPOSITORY_READ};
use cellgov_lv2_archive::{self as archive, ExtractionError};
use cellgov_ps3_abi::format::dev_flash::DEV_FLASH3_MOUNT;
use cellgov_ps3_abi::lv1::call as lv1_call;

use crate::boot_log::Level;
use crate::cli::exit::{CommandError, CommandExitCode, Diagnostic};
use crate::cli::keys::ProcessKeyVault;
use crate::cli::parse::{Globals, GlobalsRead, ReadsGlobals};
use crate::cli::reference::Examples;
use crate::cli::self_load::{decrypt_ppu_self, load_file};
use crate::commands::boot::{BootLogArgs, GuestOutputArgs};
use crate::game::StderrSink;
use crate::guest_output::{GuestOutput, GuestOutputError};
use crate::lv2_tables::{check_committed_kernel, CommittedKernelError};

use super::report::{
    progress_records, source_records, stop_records, storage_request_record, thread_records, Record,
};

pub(crate) const EXAMPLES: Examples = Examples {
    path: "dev repository-census",
    lines: &[
        "cellgov dev repository-census ../cellgov-output/lv2_kernel-3.55.elf --fw 3.55 --pup-sha256 334e60a4ef5843a688c1c6aebf0951c3259429233c7a5aca5a24f0edad78a192",
        "cellgov dev repository-census ../cellgov-output/lv2_kernel-3.55.elf --fw 3.55 --pup-sha256 334e60a4ef5843a688c1c6aebf0951c3259429233c7a5aca5a24f0edad78a192 --output-dir ../repository-census --max-steps 200000",
        "cellgov dev repository-census vfs/firmware/4.93/core_os/lv2_kernel.self --fw 4.93 --pup-sha256 158471fd834f8ea8036136b6aab43cd86c7ba73d79ca30e0af3c0fe0001cf365 --output-dir ../repository-census --dev-flash vfs/firmware/4.93/dev_flash --empty-dev-flash2 --dev-flash3 --dev-hdd0 vfs/dev_hdd0",
    ],
};

/// `cellgov dev repository-census`
#[derive(Debug, clap::Args)]
pub(crate) struct RepositoryCensusArgs {
    /// Decrypted kernel ELF, or a SELF the configured vault can open.
    #[arg(value_name = "ELF")]
    pub path: PathBuf,
    /// Select the firmware version from `pup.tsv`.
    #[arg(long, value_name = "VERSION")]
    pub fw: String,
    /// Use the source PUP's SHA-256 from `pup.tsv`.
    #[arg(long, value_name = "SHA256")]
    pub pup_sha256: String,
    /// Serve the files of this installed `dev_flash` tree to the kernel. Without it, the boot stops at the first read of `/dev_flash`.
    // The command that rewrites the committed table boots without the tree, so
    // the rows of a boot with it never go to the default directory.
    #[arg(long, value_name = "DIR", requires = "output_dir")]
    pub dev_flash: Option<PathBuf>,
    /// Serve an empty volume to the kernel for `/dev_flash2`. The layout is CellGov's own. Without it, the boot stops at the first read of `/dev_flash2`.
    #[arg(long, requires = "dev_flash")]
    pub empty_dev_flash2: bool,
    /// Serve the files of the `dev_flash3` tree beside the `--dev-flash` tree to the kernel. Without it, the boot stops at the first read of `/dev_flash3`.
    #[arg(long, requires = "dev_flash")]
    pub dev_flash3: bool,
    /// Serve the files of this tree to the kernel as the volume of `/dev_hdd0`, and an empty volume for `/dev_hdd1`. Both layouts are CellGov's own. Without it, the boot stops at the first read of the disk's volumes.
    #[arg(long, value_name = "DIR", requires = "dev_flash")]
    pub dev_hdd0: Option<PathBuf>,
    /// List each storage read and write that the kernel asked for: the device, the region, the first sector and the number of sectors.
    #[arg(long)]
    pub list_storage_requests: bool,
    /// Write the repository read table to this directory.
    #[arg(long, value_name = "DIR", default_value = "docs/reference/lv1")]
    pub output_dir: PathBuf,
    /// Stop the boot after this many runtime steps.
    #[arg(long, value_name = "N", default_value_t = 10_000_000)]
    pub max_steps: usize,
    #[command(flatten)]
    pub guest_output: GuestOutputArgs,
    #[command(flatten)]
    pub log: BootLogArgs,
}

impl ReadsGlobals for RepositoryCensusArgs {
    fn globals_read(&self) -> GlobalsRead {
        GlobalsRead {
            vfs_root: true,
            format: false,
            quiet: true,
            verbose: false,
            force_ansi: false,
        }
    }
}

#[derive(Debug, thiserror::Error)]
enum RepositoryCensusError {
    #[error(transparent)]
    PupTable(#[from] crate::lv2_tables::CommittedPupError),
    #[error(transparent)]
    Extraction(#[from] ExtractionError),
    #[error(transparent)]
    Kernel(#[from] CommittedKernelError),
    #[error("boot kernel: {0}")]
    Boot(#[from] KernelRunError),
    #[error("/dev_flash volume: {0}")]
    DevFlash(#[from] FlashVolumeError),
    #[error("/dev_flash3 volume: {0}")]
    DevFlash3(#[source] FlashVolumeError),
    #[error("/dev_hdd0 volume: {0}")]
    DevHdd0(#[from] DiskVolumeError),
    #[error(transparent)]
    DevFlashManifest(#[from] FirmwareVerifyError),
    #[error("--dev-flash holds firmware {version} of PUP {found}, and --pup-sha256 is {expected}")]
    DevFlashFirmware {
        version: String,
        found: String,
        expected: String,
    },
    #[error("no rows, {steps} steps, {reads} reads: {missing}")]
    SectorSource {
        steps: usize,
        reads: usize,
        /// The region and the reason, boxed to keep the error small.
        missing: Box<MissingSectors>,
    },
    #[error("no rows, {steps} steps, {reads} reads: {refused}")]
    SegmentKey {
        steps: usize,
        reads: usize,
        refused: RefusedSegment,
    },
    #[error("no rows, {steps} steps, {reads} reads: {refused}")]
    SegmentHostMemory {
        steps: usize,
        reads: usize,
        refused: RefusedSegment,
    },
    #[error("no rows, {steps} steps, {reads} reads, {}: {unavailable}", cellgov_log::gap_text(.what))]
    NoSegmentService {
        steps: usize,
        reads: usize,
        /// The gap of the refusal.
        what: Gap,
        unavailable: SegmentServiceUnavailable,
    },
    #[error("no rows, {steps} steps, {reads} reads: --max-steps {max_steps} reached")]
    StepCap {
        max_steps: usize,
        steps: usize,
        reads: usize,
    },
    #[error("write stdout: {source}")]
    Stdout {
        #[source]
        source: std::io::Error,
    },
    #[error(transparent)]
    MixedRead(#[from] lv1_archive::MixedRepositoryRead),
    #[error("read existing {}: {source}", path.display())]
    Read {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("parse existing {}: {source}", REPOSITORY_READ.name)]
    Parse {
        #[source]
        source: cellgov_archive::ArchiveError,
    },
    #[error("render {}: {source}", REPOSITORY_READ.name)]
    Render {
        #[source]
        source: cellgov_archive::ArchiveError,
    },
    #[error("create output directory {}: {source}", path.display())]
    CreateOutput {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("write {}: {source}", path.display())]
    Write {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error(transparent)]
    GuestOutput(#[from] GuestOutputError),
}

impl From<RepositoryCensusError> for CommandError {
    fn from(error: RepositoryCensusError) -> Self {
        let diagnostic = Diagnostic::new(format!("repository-census: {error}"));
        match error {
            RepositoryCensusError::StepCap { .. } => Self::StepCap(diagnostic),
            _ => Self::Failed(diagnostic),
        }
    }
}

/// Runs `cellgov dev repository-census`. The global `--quiet` mutes the
/// guest's text.
pub(crate) fn run(
    args: &RepositoryCensusArgs,
    globals: &Globals,
) -> Result<CommandExitCode, CommandError> {
    args.log.hold();
    let vfs_root = crate::cli::title::resolve_ps3_vfs_root(globals.vfs_root.as_deref())?;
    let raw = load_file(&args.path.to_string_lossy())?;
    let elf = decrypt_ppu_self(&raw, &args.path.to_string_lossy(), &vfs_root)?;
    let mut out = std::io::stdout().lock();
    let guest = open_guest_output(args, globals.quiet).map_err(RepositoryCensusError::from)?;
    let subject = crate::boot_log::Subject {
        id: Some("lv2-kernel".to_string()),
        title: Some(format!("none, the LV2 kernel {}", args.path.display())),
        firmware: Some(args.fw.clone()),
    };
    let log = args.log.clone();
    let guest = guest.with_later_log(move || log.open(&vfs_root, &subject));
    let boot = emit(&StderrSink { guest }, args, &elf, &mut out)?;
    crate::boot_log::stopped(crate::boot_log::Stop {
        outcome: "boot stopped",
        steps: boot.steps,
    });
    let nodes: BTreeSet<_> = boot.repository_reads.iter().map(|read| read.key).collect();
    let end = format!(
        "{} reads, {} nodes, {}/{}",
        boot.repository_reads.len(),
        nodes.len(),
        args.output_dir.display(),
        REPOSITORY_READ.file()
    );
    write_record(out, &Record::new(Level::Info, "repository-census", end))?;
    Ok(CommandExitCode::SUCCESS)
}

/// Opens the guest output of `args`. An emptied table would lose the rows of
/// every other PUP, so the raw file cannot be the table.
///
/// # Errors
///
/// Returns the errors of [`GuestOutput::open`].
pub(crate) fn open_guest_output(
    args: &RepositoryCensusArgs,
    quiet: bool,
) -> Result<GuestOutput, GuestOutputError> {
    let table = args.output_dir.join(REPOSITORY_READ.file());
    let others = [
        ("the kernel", args.path.clone()),
        ("the repository read table", table),
    ];
    GuestOutput::open(&args.guest_output, quiet, &others)
}

/// Writes the line of `record` to `out`, the command's stdout, and copies it
/// to the boot log.
///
/// # Errors
///
/// Returns [`RepositoryCensusError::Stdout`] if `out` does not take the line, for example because
/// its reader closed the pipe.
fn write_record(
    mut out: impl std::io::Write,
    record: &Record,
) -> Result<(), RepositoryCensusError> {
    if record.is_end {
        crate::boot_log::copy_end(record.level, &record.line);
    } else {
        crate::boot_log::copy(record.level, &record.line);
    }
    writeln!(out, "{}", record.line).map_err(|source| RepositoryCensusError::Stdout { source })
}

/// Boots `elf`, replaces the PUP's rows in the table, and writes one line to `out` for each of these:
/// - the inputs of the run;
/// - where the run entered its first process, and how far it ran;
/// - the last program and the last PRX module that the run opened;
/// - each storage request of the run, if `args` asks for them;
/// - what the run had no model or no input for;
/// - why the run stopped, and the state of both hardware threads.
fn emit(
    sink: &StderrSink,
    args: &RepositoryCensusArgs,
    elf: &[u8],
    mut out: impl std::io::Write,
) -> Result<KernelRun, RepositoryCensusError> {
    let pups = crate::lv2_tables::committed_pup_rows()?;
    archive::select_pup(&pups, &args.pup_sha256, &args.fw)?;
    if let Some(tree) = &args.dev_flash {
        check_dev_flash_pup(tree, &args.pup_sha256)?;
    }
    check_committed_kernel(&args.pup_sha256, elf)?;
    let mut services = volumes(args)?;
    let no_segments = match SelfSegmentService::new(&ProcessKeyVault) {
        Ok(service) => {
            services.segments = Some(Arc::new(service));
            None
        }
        Err(unavailable) => Some(unavailable),
    };
    // A refusal above starts no boot, so it must not remove an old run.
    sink.guest.start_log();
    let boot = run_kernel_narrated(elf, &args.fw, args.max_steps, &services, sink)?;
    let guest_output = sink.guest.finish();
    // A run that gives no rows also gets its report.
    for record in report(args, &boot, no_segments.as_ref()) {
        write_record(&mut out, &record)?;
    }
    check_segments(&boot, no_segments.as_ref())?;
    let fresh = census_rows(&args.pup_sha256, args.max_steps, &boot)?;
    let path = args.output_dir.join(REPOSITORY_READ.file());
    let mut rows = load_existing(&path)?;
    lv1_archive::replace_repository_reads(&mut rows, &args.pup_sha256, fresh);
    let text = lv1_archive::repository_read_tsv(&rows)
        .map_err(|source| RepositoryCensusError::Render { source })?;
    write(&path, &text)?;
    guest_output?;
    Ok(boot)
}

/// The volumes of the flash device and of the disk that `args` selects.
///
/// # Errors
///
/// - Returns [`RepositoryCensusError::DevFlash`] if the `--dev-flash` tree gives no volume.
/// - Returns [`RepositoryCensusError::DevFlash3`] if the tree beside it gives no volume.
/// - Returns [`RepositoryCensusError::DevHdd0`] if the `--dev-hdd0` tree gives no volume.
fn volumes(args: &RepositoryCensusArgs) -> Result<KernelServices, RepositoryCensusError> {
    let mut services = KernelServices::default();
    if let Some(tree) = &args.dev_flash {
        services.dev_flash = Some(Arc::new(FlashVolume::of_tree(tree)?));
        if args.dev_flash3 {
            // One install writes both trees, so the PUP of the first is also that of the second.
            let volume = FlashVolume::of_dev_flash3_tree(&dev_flash3_beside(tree))
                .map_err(RepositoryCensusError::DevFlash3)?;
            services.dev_flash3 = Some(Arc::new(volume));
        }
    }
    if args.empty_dev_flash2 {
        services.dev_flash2 = Some(Arc::new(FlashVolume::empty_dev_flash2()));
    }
    if let Some(tree) = &args.dev_hdd0 {
        services.dev_hdd0 = Some(Arc::new(DiskVolume::of_tree(tree)?));
        services.dev_hdd1 = Some(Arc::new(CacheVolume::empty()));
    }
    Ok(services)
}

/// The `dev_flash3` tree beside the `dev_flash` tree `tree`.
fn dev_flash3_beside(tree: &Path) -> PathBuf {
    match tree.file_name() {
        Some(_) => tree.with_file_name(DEV_FLASH3_MOUNT),
        // A path such as `.` ends with no name to replace.
        None => tree.join("..").join(DEV_FLASH3_MOUNT),
    }
}

/// The records of [`emit`] for `boot`. `no_segments` says why the boot has no
/// program segment service.
fn report(
    args: &RepositoryCensusArgs,
    boot: &KernelRun,
    no_segments: Option<&SegmentServiceUnavailable>,
) -> Vec<Record> {
    let pup = format!("{} of PUP {}", args.fw, args.pup_sha256);
    let mut records = vec![Record::new(Level::Debug, "firmware", pup)];
    records.extend(source_records(boot));
    if let Some(identity) = boot.segment_service {
        let text = format!("program segment service {}", Sha256(identity).to_hex());
        records.push(Record::new(Level::Debug, "lv1", text));
    }
    records.extend(no_segments.map(|reason| Record::new(Level::Warn, "lv1", reason)));
    let refused = boot.refused_segments.iter();
    records.extend(refused.map(|refused| Record::new(Level::Warn, "lv1", refused)));
    records.extend(progress_records(boot));
    records.extend(opened_records(
        args,
        "program",
        boot.last_opened_program.as_ref(),
    ));
    records.extend(opened_records(
        args,
        "module",
        boot.last_opened_module.as_ref(),
    ));
    if args.list_storage_requests {
        records.extend(boot.storage_requests.iter().map(storage_request_record));
    }
    if args.empty_dev_flash2 {
        const FILES: Gap = Gap::not_modelled(System::Storage, "the files of /dev_flash2")
            .needs("the list of the files that the shell expects there");
        records.push(Record::gap(&FILES));
    }
    records.extend(stop_records(boot, args.max_steps));
    records.extend(thread_records(0, boot.thread0.as_ref()));
    records.extend(thread_records(1, boot.thread1.as_ref()));
    records
}

/// The last `kind` that a boot opened, by its path in the guest. `last` is the request for one of
/// its segments, which the segment service accepted. The service can still refuse the bytes of the
/// segment.
///
/// The kernel gives the hypervisor the header of the file and no path. So the text names each
/// file with that header in the trees that `args` serves. A tree whose search failed gets a warning.
fn opened_records(
    args: &RepositoryCensusArgs,
    kind: &str,
    last: Option<&SegmentRequest>,
) -> Vec<Record> {
    let Some(request) = last else {
        return vec![Record::new(
            Level::Info,
            "boot",
            format!("no {kind} opened"),
        )];
    };
    let flash = args.dev_flash.as_deref();
    let flash3 = flash.filter(|_| args.dev_flash3).map(dev_flash3_beside);
    let trees = [
        ("dev_flash", flash),
        (DEV_FLASH3_MOUNT, flash3.as_deref()),
        ("dev_hdd0", args.dev_hdd0.as_deref()),
    ];
    let mut paths = Vec::new();
    let mut failures = Vec::new();
    for (mount, tree) in trees {
        let Some(tree) = tree else { continue };
        match program_paths(tree, request.header()) {
            Ok(found) => paths.extend(found.iter().map(|path| format!("/{mount}/{path}"))),
            Err(error) => failures.push(Record::new(
                Level::Warn,
                "boot",
                format!("search /{mount} for the last {kind}: {error}"),
            )),
        }
    }
    let path = match (paths.is_empty(), failures.is_empty()) {
        (false, _) => paths.join(" or "),
        // The guest can also open a file that it wrote to a volume in this run.
        (true, true) => "not in the trees".to_string(),
        // The file can be in a tree whose search failed.
        (true, false) => "at an unknown path".to_string(),
    };
    let mut records = vec![Record::new(
        Level::Info,
        "boot",
        format!("last {kind} {path}"),
    )];
    records.append(&mut failures);
    records
}

/// Checks that the reads of `boot` do not depend on the keys or the memory of this host.
///
/// The kernel takes another path after a failed authentication. A boot with no service stops at its
/// first program segment request, and a boot on a host with too little memory stops at a large
/// segment. The rows of such a boot must not replace rows in the table.
///
/// # Errors
///
/// - Returns [`RepositoryCensusError::SegmentKey`] if the service had no key for a program.
/// - Returns [`RepositoryCensusError::SegmentHostMemory`] if the host had no memory for a segment.
/// - Returns [`RepositoryCensusError::NoSegmentService`] if the boot stopped at a program segment
///   request and `no_segments` says why it has no service.
fn check_segments(
    boot: &KernelRun,
    no_segments: Option<&SegmentServiceUnavailable>,
) -> Result<(), RepositoryCensusError> {
    let (steps, reads) = (boot.steps, boot.repository_reads.len());
    for &refused in &boot.refused_segments {
        match refused.reason {
            SegmentRefusal::NoKey => {
                return Err(RepositoryCensusError::SegmentKey {
                    steps,
                    reads,
                    refused,
                })
            }
            SegmentRefusal::NoHostMemory => {
                return Err(RepositoryCensusError::SegmentHostMemory {
                    steps,
                    reads,
                    refused,
                })
            }
            // Each other reason is the same on each host.
            SegmentRefusal::Damaged { .. } | SegmentRefusal::Unsupported { .. } => {}
        }
    }
    match (&boot.stop, no_segments) {
        (
            KernelRunStop::Refused(HypercallRefusal::UnmodelledInput {
                number: lv1_call::AUTHENTICATE_PROGRAM_SEGMENT,
                what,
                ..
            }),
            Some(unavailable),
        ) => Err(RepositoryCensusError::NoSegmentService {
            steps,
            reads,
            what: *what,
            unavailable: unavailable.clone(),
        }),
        _ => Ok(()),
    }
}

/// Checks that the installed `dev_flash` tree `tree` comes from the PUP
/// `pup_sha256`, which the census rows name.
///
/// # Errors
///
/// - Returns [`RepositoryCensusError::DevFlashManifest`] if the tree has no manifest that CellGov
///   can read.
/// - Returns [`RepositoryCensusError::DevFlashFirmware`] if the manifest names another PUP.
fn check_dev_flash_pup(tree: &Path, pup_sha256: &str) -> Result<(), RepositoryCensusError> {
    let firmware = load_manifest(tree)?.firmware;
    let found = firmware.pup_sha256.to_hex();
    if found != pup_sha256 {
        return Err(RepositoryCensusError::DevFlashFirmware {
            version: firmware.version,
            found,
            expected: pup_sha256.to_string(),
        });
    }
    Ok(())
}

/// Converts one kernel boot's repository reads into rows for `pup_sha256`.
///
/// A capped boot stops where the cap falls, and a boot whose sector source fails stops where the
/// host did not give a file. The rows of such a boot must not replace rows in the table.
///
/// # Errors
///
/// - Returns [`RepositoryCensusError::StepCap`] if the boot reached its step cap.
/// - Returns [`RepositoryCensusError::SectorSource`] if the boot stopped because a sector source
///   gave no bytes. A boot with no source for the region is a census end.
/// - Returns [`RepositoryCensusError::MixedRead`] if
///   [`lv1_archive::repository_read_rows_of`] refuses the reads.
fn census_rows(
    pup_sha256: &str,
    max_steps: usize,
    boot: &KernelRun,
) -> Result<Vec<RepositoryReadRow>, RepositoryCensusError> {
    if matches!(boot.stop, KernelRunStop::StepCap) {
        return Err(RepositoryCensusError::StepCap {
            max_steps,
            steps: boot.steps,
            reads: boot.repository_reads.len(),
        });
    }
    match &boot.missing_sectors {
        Some(missing @ MissingSectors::Source { .. }) => {
            return Err(RepositoryCensusError::SectorSource {
                steps: boot.steps,
                reads: boot.repository_reads.len(),
                missing: Box::new(missing.clone()),
            });
        }
        // Each other reason is the same on each host, so the boot is a census end.
        Some(
            MissingSectors::NoSource { .. }
            | MissingSectors::FlagClear { .. }
            | MissingSectors::FlagSet { .. },
        )
        | None => {}
    }
    lv1_archive::repository_read_rows_of(pup_sha256, &boot.repository_reads)
        .map_err(RepositoryCensusError::from)
}

/// The rows of the table at `path`, or none when no table is there.
fn load_existing(path: &Path) -> Result<Vec<RepositoryReadRow>, RepositoryCensusError> {
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(source) => {
            return Err(RepositoryCensusError::Read {
                path: path.to_path_buf(),
                source,
            })
        }
    };
    cellgov_archive::parse(&REPOSITORY_READ, &text)
        .and_then(|table| lv1_archive::repository_read_rows(&table))
        .map_err(|source| RepositoryCensusError::Parse { source })
}

fn write(path: &Path, text: &str) -> Result<(), RepositoryCensusError> {
    let parent = path.parent().unwrap_or_else(|| Path::new("."));
    std::fs::create_dir_all(parent).map_err(|source| RepositoryCensusError::CreateOutput {
        path: parent.to_path_buf(),
        source,
    })?;
    std::fs::write(path, text).map_err(|source| RepositoryCensusError::Write {
        path: path.to_path_buf(),
        source,
    })
}

#[cfg(test)]
#[path = "tests/command_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "tests/position_tests.rs"]
mod position_tests;

#[cfg(test)]
#[path = "tests/segment_tests.rs"]
mod segment_tests;

#[cfg(test)]
#[path = "tests/stop_tests.rs"]
mod stop_tests;

#[cfg(test)]
#[path = "tests/device_stop_tests.rs"]
mod device_stop_tests;

#[cfg(test)]
#[path = "tests/owned_stop_tests.rs"]
mod owned_stop_tests;

#[cfg(test)]
#[path = "tests/owned_overlap_tests.rs"]
mod owned_overlap_tests;

#[cfg(test)]
#[path = "tests/gpu_stop_tests.rs"]
mod gpu_stop_tests;

#[cfg(test)]
#[path = "tests/spe_stop_tests.rs"]
mod spe_stop_tests;
