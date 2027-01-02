//! Lists PRX imports and matches `--at` against unrelocated stub addresses.
//! `--save-elf` writes the same bytes that the import parser reads.

use std::path::PathBuf;

use cellgov_ps3_abi::format::elf::ELF_MAGIC;

use crate::cli::exit::{CommandError, CommandExitCode};
use crate::cli::parse::value;
use crate::cli::parse::{Globals, GlobalsRead, Reads, ReadsGlobals};
use crate::cli::reference::Examples;
use crate::cli::self_load::SCE_INPUT_USAGE_NOTE;

pub(super) const EXAMPLES: Examples = Examples {
    path: "dev prx-imports",
    lines: &[
        "cellgov dev prx-imports vfs/dev_flash/sys/external/libsysmodule.sprx",
        "cellgov dev prx-imports dumps/EBOOT.BIN --module cellGcmSys",
    ],
};

/// `cellgov dev prx-imports`
#[derive(Debug, clap::Args)]
#[command(after_help = SCE_INPUT_USAGE_NOTE)]
pub(crate) struct PrxImportsArgs {
    /// A `.prx`, `.sprx`, or title executable.
    #[arg(value_name = "PATH")]
    pub path: PathBuf,
    /// Show only the import whose stub sits at this file-relative
    /// address.
    #[arg(long, value_name = "HEX", value_parser = value::hex_u32)]
    pub at: Option<u32>,
    /// Show only imports from this module.
    #[arg(long, value_name = "NAME")]
    pub module: Option<String>,
    /// Write the decrypted plaintext ELF here.
    #[arg(long, value_name = "PATH")]
    pub save_elf: Option<PathBuf>,
}

impl ReadsGlobals for PrxImportsArgs {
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

impl PrxImportsArgs {
    /// The caller reports a file-wide tally only for an unfiltered run.
    pub fn is_unfiltered(&self) -> bool {
        self.at.is_none() && self.module.is_none()
    }
}

const NAME_COLUMN_WIDTH: usize = 49;

fn fit_name_column(name: &str) -> String {
    if name.chars().count() <= NAME_COLUMN_WIDTH {
        name.to_string()
    } else {
        let head: String = name.chars().take(NAME_COLUMN_WIDTH - 3).collect();
        format!("{head}...")
    }
}

#[derive(Debug, PartialEq, Eq)]
enum SourceKind {
    Elf,
    SceWrapped,
}

impl SourceKind {
    fn as_label(&self) -> &'static str {
        match self {
            Self::Elf => "ELF",
            Self::SceWrapped => "SCE -> ELF",
        }
    }
}

#[derive(Debug, PartialEq, Eq, thiserror::Error)]
enum LoadError {
    #[error("PRX too small for header (got {len} bytes)")]
    TooSmall { len: usize },
    #[error("PRX bad magic: got {:02x} {:02x} {:02x} {:02x}", magic[0], magic[1], magic[2], magic[3])]
    BadMagic { magic: [u8; 4] },
}

/// Read `path` and return its plaintext ELF bytes plus the source
/// kind. Auto-detects SCE wrappers by magic and decrypts them; NPDRM
/// SELFs resolve their RAP from `vfs_root`'s exdata directory.
fn load_elf_bytes(
    path: &std::path::Path,
    vfs_root: &std::path::Path,
) -> Result<(Vec<u8>, SourceKind), CommandError> {
    let raw = std::fs::read(path).map_err(|error| {
        CommandError::failed(format!("prx-imports: read {}: {error}", path.display()))
    })?;
    match classify_source(&raw) {
        Ok(SourceKind::Elf) => Ok((raw, SourceKind::Elf)),
        Ok(SourceKind::SceWrapped) => {
            let elf = crate::cli::self_load::decrypt_ppu_self(
                &raw,
                &path.display().to_string(),
                vfs_root,
            )?;
            Ok((elf, SourceKind::SceWrapped))
        }
        Err(LoadError::TooSmall { len }) => Err(CommandError::failed(format!(
            "prx-imports: {} is {len} byte(s); needs at least {} for an ELF64 header",
            path.display(),
            cellgov_ps3_abi::format::elf::ELF_HEADER_SIZE,
        ))),
        Err(LoadError::BadMagic { magic }) => Err(CommandError::failed(format!(
            "prx-imports: {} has unrecognized magic 0x{:02x}{:02x}{:02x}{:02x} \
             (expected ELF or SCE)",
            path.display(),
            magic[0],
            magic[1],
            magic[2],
            magic[3]
        ))),
    }
}

/// Classify `raw` as a plaintext ELF or an SCE wrapper.
///
/// The SCE test is the SELF loader's own, so an input this command
/// decrypts is one the loader would decrypt.
fn classify_source(raw: &[u8]) -> Result<SourceKind, LoadError> {
    if raw.len() < cellgov_ps3_abi::format::elf::ELF_HEADER_SIZE {
        return Err(LoadError::TooSmall { len: raw.len() });
    }
    if cellgov_install::self_image::is_sce_wrapped(raw) {
        return Ok(SourceKind::SceWrapped);
    }
    let magic = [raw[0], raw[1], raw[2], raw[3]];
    if magic == ELF_MAGIC {
        return Ok(SourceKind::Elf);
    }
    Err(LoadError::BadMagic { magic })
}

pub(super) fn run(
    parsed: &PrxImportsArgs,
    globals: &Globals,
) -> Result<CommandExitCode, CommandError> {
    let vfs_root = crate::cli::title::resolve_ps3_vfs_root(globals.vfs_root.as_deref())?;
    let (elf_bytes, source_kind) = load_elf_bytes(&parsed.path, &vfs_root)?;
    if let Some(out) = &parsed.save_elf {
        save_plaintext_elf(out, &elf_bytes)?;
    }
    let identity = module_identity_or_note(&elf_bytes, &parsed.path);
    let modules = cellgov_ppu::prx::parse_imports(&elf_bytes).map_err(|error| {
        CommandError::failed(format!("prx-imports: parse_imports failed: {error}"))
    })?;
    print_header(parsed, &source_kind, identity.as_ref(), &modules);
    let table = print_module_table(parsed, &modules);
    report_filter_misses(parsed, &modules, &table);
    report_empty_modules(parsed, &table.empty_modules);
    Ok(CommandExitCode::SUCCESS)
}

fn save_plaintext_elf(out: &std::path::Path, elf_bytes: &[u8]) -> Result<(), CommandError> {
    std::fs::write(out, elf_bytes).map_err(|error| {
        CommandError::failed(format!(
            "prx-imports: --save-elf write {}: {error}",
            out.display()
        ))
    })?;
    println!(
        "prx-imports: wrote {} byte(s) of plaintext ELF to {}",
        elf_bytes.len(),
        out.display()
    );
    Ok(())
}

/// Reports metadata parse errors to stderr and lets the caller print the import table.
fn module_identity_or_note(
    elf_bytes: &[u8],
    path: &std::path::Path,
) -> Option<cellgov_ppu::sprx::ParsedPrx> {
    match cellgov_ppu::sprx::module_identity(elf_bytes) {
        Ok(p) => p,
        Err(e) => {
            eprintln!(
                "prx-imports: {}: PRX module info: {e}; \
                 module name, export namespaces, segment geometry, module TOC \
                 and entry-point OPDs omitted from the listing",
                path.display(),
            );
            None
        }
    }
}

fn print_header(
    parsed: &PrxImportsArgs,
    source_kind: &SourceKind,
    identity: Option<&cellgov_ppu::sprx::ParsedPrx>,
    modules: &[cellgov_ppu::prx::ImportedModule],
) {
    let total_funcs: usize = modules.iter().map(|m| m.functions.len()).sum();
    let path_str = parsed.path.to_string_lossy().replace('\\', "/");

    println!("# PRX Import Inventory");
    println!();
    println!("- File: `{path_str}`");
    println!("- Source: {}", source_kind.as_label());
    if let Some(p) = identity {
        print_identity(p);
    }
    println!("- Modules imported: {}", modules.len());
    println!("- Functions imported: {total_funcs}");
    if let Some(a) = parsed.at {
        println!("- Filter: --at 0x{a:08x}");
    }
    if let Some(m) = &parsed.module {
        println!("- Filter: --module {m}");
    }
    println!();
}

fn print_identity(p: &cellgov_ppu::sprx::ParsedPrx) {
    println!("- Module name: `{}`", p.name);
    let ns_names: Vec<&str> = p.exports.iter().map(|e| e.name.as_str()).collect();
    if ns_names.is_empty() {
        println!("- Exports under: <none>");
    } else {
        println!("- Exports under: {}", ns_names.join(", "));
    }
    // Add the PRX load base before comparing these addresses with a boot's fault PC.
    println!(
        "- Text segment: vaddr 0x{:08x} (unrelocated), 0x{:x} byte(s)",
        p.text.vaddr, p.text.memsz
    );
    println!(
        "- Data segment: vaddr 0x{:08x} (unrelocated), 0x{:x} byte(s)",
        p.data.vaddr, p.data.memsz
    );
    println!("- Module TOC: 0x{:08x} (unrelocated)", p.toc);
    println!("- module_start: {}", describe_opd(p.module_start));
    println!("- module_stop: {}", describe_opd(p.module_stop));
}

struct ModuleTable {
    /// Imports printed.
    matched: usize,
    /// `--module` named a module the table holds, or no `--module`.
    module_seen: bool,
    /// Modules in the filter that declare no functions.
    empty_modules: Vec<String>,
}

fn print_module_table(
    parsed: &PrxImportsArgs,
    modules: &[cellgov_ppu::prx::ImportedModule],
) -> ModuleTable {
    let mut table = ModuleTable {
        matched: 0,
        module_seen: parsed.module.is_none(),
        empty_modules: Vec::new(),
    };
    for module in modules {
        if let Some(want) = &parsed.module {
            if module.name != *want {
                continue;
            }
            table.module_seen = true;
        }
        if module.functions.is_empty() {
            table.empty_modules.push(module.name.clone());
            continue;
        }
        let matches: Vec<_> = module
            .functions
            .iter()
            .filter(|f| parsed.at.is_none_or(|a| f.stub_addr == a))
            .collect();
        if matches.is_empty() {
            continue;
        }
        table.matched += print_functions(&module.name, &matches);
    }
    if parsed.at.is_some() || parsed.module.is_some() {
        println!("Matched {} import(s).", table.matched);
    }
    table
}

fn print_functions(module: &str, matches: &[&cellgov_ppu::prx::ImportedFunction]) -> usize {
    println!(
        "## {} ({} function{})",
        module,
        matches.len(),
        if matches.len() == 1 { "" } else { "s" }
    );
    println!();
    println!(
        "| NID        | Stub addr   | Name                                              | Class           |"
    );
    println!(
        "|------------|-------------|---------------------------------------------------|-----------------|"
    );
    for f in matches {
        let name = cellgov_ps3_abi::nid::lookup(f.nid)
            .map(|(_m, n)| n)
            .unwrap_or("<unknown>");
        let class_cell = cellgov_ppu::prx::stub_classification(f.nid).as_str();
        println!(
            "| 0x{:08x} | 0x{:08x}  | {:<width$} | {:<15} |",
            f.nid,
            f.stub_addr,
            fit_name_column(name),
            class_cell,
            width = NAME_COLUMN_WIDTH,
        );
    }
    println!();
    matches.len()
}

/// Say on stderr why a filter matched nothing: a `--module` absent or
/// empty, and the stub nearest an `--at` that hit none.
fn report_filter_misses(
    parsed: &PrxImportsArgs,
    modules: &[cellgov_ppu::prx::ImportedModule],
    table: &ModuleTable,
) {
    if let Some(want) = &parsed.module {
        if !table.module_seen {
            eprintln!(
                "prx-imports: --module {want:?} not found in {} imported module(s)",
                modules.len()
            );
        } else if table.empty_modules.iter().any(|n| n == want) {
            eprintln!("prx-imports: --module {want:?} declares no functions");
        }
    }
    if let (Some(target), 0) = (parsed.at, table.matched) {
        let scope: Vec<&cellgov_ppu::prx::ImportedModule> = match &parsed.module {
            Some(want) => modules.iter().filter(|m| m.name == *want).collect(),
            None => modules.iter().collect(),
        };
        if let Some(hint) = nearest_stub_hint(scope, target) {
            eprintln!("prx-imports: {hint}");
        }
    }
}

/// Omits the file-wide empty-module count from a filtered listing.
fn report_empty_modules(parsed: &PrxImportsArgs, empty_modules: &[String]) {
    if !parsed.is_unfiltered() || empty_modules.is_empty() {
        return;
    }
    eprintln!(
        "prx-imports: {} module(s) declared in the import table have no functions; \
         omitted from the listing:",
        empty_modules.len()
    );
    for name in empty_modules {
        eprintln!("  {name}");
    }
}

/// Render an entry-point OPD, in the listing's unrelocated PRX-space vaddrs.
///
/// The parser returns `None` for two cases:
///
/// - the module exports no such entry point;
/// - the located OPD pairs its entry with TOC 0, which the parser
///   refuses as a corrupt descriptor.
fn describe_opd(opd: Option<cellgov_ppu::sprx::PrxOpd>) -> String {
    match opd {
        Some(o) => format!(
            "OPD 0x{:08x} -> code 0x{:08x}, toc 0x{:08x}",
            o.opd_vaddr, o.code, o.toc
        ),
        None => "<none> (not exported, or its OPD carries toc 0)".to_string(),
    }
}

fn nearest_stub_hint<'a>(
    modules: impl IntoIterator<Item = &'a cellgov_ppu::prx::ImportedModule>,
    target: u32,
) -> Option<String> {
    cellgov_ppu::prx::nearest_stub(modules, target).map(|nearest| {
        format!(
            "no exact match for 0x{target:08x}; nearest declared stub is \
             {}::0x{:08x} (distance {} byte(s))",
            nearest.module, nearest.stub_addr, nearest.distance,
        )
    })
}

#[cfg(test)]
#[path = "tests/prx_imports_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "tests/prx_imports_opd_tests.rs"]
mod opd_tests;
