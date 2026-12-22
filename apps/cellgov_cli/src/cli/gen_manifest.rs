//! `dev gen-manifest` builds a title manifest stub from an install record.
//! It preserves existing manifests and reports the generated identity for review.

use std::path::{Path, PathBuf};

use cellgov_install::store::{
    base_system_ver, preflight, record_rel_path, Artifact, ArtifactKind, FloorReadError,
    InstallRecord, StoreLayout, TitleId, TitleRecord, VersionKey, DISC_DISTRIBUTION,
};
use cellgov_ps3_abi::format::dev_flash::{FLASH_MOUNT, VSH_MODULE_DIR, VSH_SELF};
use cellgov_ps3_abi::format::param_sfo::PS3_SYSTEM_VER_KEY;

use crate::cli::exit::{CommandError, CommandExitCode};
use crate::cli::parse::GenManifestArgs;
use crate::cli::title::DEFAULT_TITLE_REGISTRY_DIR;
use cellgov_boot::manifest::{TitleManifest, REFERENCE_FIRMWARE};

/// Registry key of the system software a firmware image ships.
const VSH_CONTENT_ID: &str = "VSH";

/// The system software's directory, as the manifest's `[source] path`
/// spells it: relative to a firmware entry, `/`-separated.
fn vsh_source_path() -> String {
    format!("{FLASH_MOUNT}/{VSH_MODULE_DIR}")
}

/// The system software's `[title] distribution` tag.
const VSH_DISTRIBUTION: &str = "firmware-exec";

/// Checks the store before default record lookup.
fn installs_checked(store_root: &Path) -> Result<PathBuf, CommandError> {
    preflight(store_root)
        .map_err(|error| CommandError::failed(format!("gen-manifest failed: {error}")))?;
    Ok(StoreLayout::new(store_root).installs_dir())
}

/// The base record for `title_id` under an `installs/` directory.
///
/// `--installs` names the record directory itself, so the path is built
/// from the same relative arithmetic [`StoreLayout::record_path`] uses
/// below a VFS root.
fn base_record_under(installs: &Path, title_id: &str) -> Result<PathBuf, CommandError> {
    let title_id = TitleId::new(title_id)
        .map_err(|error| CommandError::failed(format!("gen-manifest --title-id: {error}")))?;
    Ok(installs.join(record_rel_path(&Artifact::TitleBase { title_id })))
}

/// The firmware record for `version` under an `installs/` directory.
///
/// See [`base_record_under`] for why the path is built relatively.
fn firmware_record_under(installs: &Path, version: &str) -> Result<PathBuf, CommandError> {
    let version = VersionKey::new(version)
        .map_err(|error| CommandError::failed(format!("gen-manifest --firmware: {error}")))?;
    Ok(installs.join(record_rel_path(&Artifact::Firmware { version })))
}

/// Escape a string for a double-quoted TOML basic string.
fn toml_escape(s: &str) -> String {
    s.replace('\\', "\\\\").replace('"', "\\\"")
}

pub(crate) fn run(
    args: &GenManifestArgs,
    vfs_flag: Option<&Path>,
) -> Result<CommandExitCode, CommandError> {
    // Defer root resolution until a read needs it. Use the same root for the record and title tree.
    let store_root = || super::store::read::store_root(vfs_flag);
    let (record_path, asked) = resolve_record_path(args, &store_root)?;
    let registry = args
        .registry
        .clone()
        .unwrap_or_else(|| PathBuf::from(DEFAULT_TITLE_REGISTRY_DIR));
    let force = args.force;

    let text = std::fs::read_to_string(&record_path).map_err(|error| {
        CommandError::failed(format!("failed to read {}: {error}", record_path.display()))
    })?;
    let record = InstallRecord::parse(&text).map_err(|error| {
        CommandError::failed(format!("parse {}: {error}", record_path.display()))
    })?;
    if let Some(refusal) = selector_mismatch(asked, &record, &record_path) {
        return Err(CommandError::failed(refusal));
    }

    let generated = Generated::from_record(&record, &record_path, store_root)?;
    let manifest_path = registry.join(format!("{}.toml", generated.content_id()));

    let stub = generated.render_stub(&record_path);
    // Validate before reporting or writing so both paths refuse the same invalid stub.
    if let Err(e) = TitleManifest::load_from_text(&stub, &manifest_path) {
        return Err(CommandError::failed(format!(
            "the stub generated from {} is not a title manifest: {e}",
            record_path.display()
        )));
    }

    if manifest_path.exists() && !force {
        println!(
            "title manifest {} already exists; not overwriting (curated fields preserved).",
            manifest_path.display()
        );
        println!("  generated identity from {}:", record_path.display());
        generated.print_identity();
        println!("  reconcile by hand if any generated field drifted.");
        return Ok(CommandExitCode::SUCCESS);
    }

    if let Some(parent) = manifest_path.parent() {
        std::fs::create_dir_all(parent).map_err(|error| {
            CommandError::failed(format!("create {}: {error}", parent.display()))
        })?;
    }
    std::fs::write(&manifest_path, stub).map_err(|error| {
        CommandError::failed(format!("write {}: {error}", manifest_path.display()))
    })?;
    println!("wrote title-manifest stub {}", manifest_path.display());
    println!(
        "  fill in the curated fields ({}).",
        generated.curated_fields()
    );
    Ok(CommandExitCode::SUCCESS)
}

/// Resolves the record path and the kind implied by the selector.
/// `--record` supplies a path without requiring a kind.
fn resolve_record_path(
    args: &GenManifestArgs,
    store_root: &impl Fn() -> Result<PathBuf, CommandError>,
) -> Result<(PathBuf, Option<ArtifactKind>), CommandError> {
    let lookup = |id: &str,
                  resolve: fn(&Path, &str) -> Result<PathBuf, CommandError>|
     -> Result<PathBuf, CommandError> {
        let installs = match &args.installs {
            Some(installs) => installs.clone(),
            None => installs_checked(&store_root()?)?,
        };
        resolve(&installs, id)
    };
    match (&args.record, &args.title_id, &args.firmware) {
        (Some(p), _, _) => Ok((p.clone(), None)),
        (None, Some(id), _) => Ok((
            lookup(id, base_record_under)?,
            Some(ArtifactKind::TitleBase),
        )),
        (None, None, Some(version)) => Ok((
            lookup(version, firmware_record_under)?,
            Some(ArtifactKind::Firmware),
        )),
        (None, None, None) => Err(CommandError::failed(
            "gen-manifest requires --record <path>, --title-id <id>, or --firmware <version>",
        )),
    }
}

fn selector_mismatch(
    asked: Option<ArtifactKind>,
    record: &InstallRecord,
    record_path: &Path,
) -> Option<String> {
    let asked = asked?;
    let found = record.artifact.kind;
    (found != asked).then(|| {
        format!(
            "{} declares a {} entry where a {} record is looked up; generating from it \
             would write the manifest for something else. Pass --record <path> to \
             generate from this record as it declares itself",
            record_path.display(),
            found.as_str(),
            asked.as_str(),
        )
    })
}

/// Which manifest a record generates, and what it fills in.
enum Generated {
    /// A title manifest, from the identity the install recorded.
    Title(TitleFields),
    /// The system software's manifest, whose generated fields are the
    /// same in every firmware tree.
    Firmware,
}

impl Generated {
    /// Only a title record calls `store_root`, to find the installed
    /// tree that states its `system_ver`.
    fn from_record(
        record: &InstallRecord,
        record_path: &Path,
        store_root: impl FnOnce() -> Result<PathBuf, CommandError>,
    ) -> Result<Self, CommandError> {
        match (record.artifact.kind, record.title.as_ref()) {
            (ArtifactKind::Firmware, _) => Ok(Self::Firmware),
            // An update record names a title, but its `distribution`
            // is the update's own tag, which no title manifest holds.
            (ArtifactKind::TitleUpdate, _) => Err(CommandError::failed(format!(
                "{} describes a {} entry; a manifest is generated from the title's base record",
                record_path.display(),
                record.artifact.kind.as_str()
            ))),
            (ArtifactKind::TitleBase, Some(title)) => {
                let system_ver = base_system_ver(&store_root()?, record, title)
                    .map_err(|error| CommandError::failed(floor_refusal(&error, record_path)))?;
                Ok(Self::Title(TitleFields::from_record(
                    record, title, system_ver,
                )))
            }
            (ArtifactKind::TitleBase, None) => Err(CommandError::failed(format!(
                "{} describes a {} entry, which names no title",
                record_path.display(),
                record.artifact.kind.as_str()
            ))),
        }
    }

    /// The registry key, which names the file the stub is written to.
    fn content_id(&self) -> &str {
        match self {
            Self::Title(t) => &t.content_id,
            Self::Firmware => VSH_CONTENT_ID,
        }
    }

    fn curated_fields(&self) -> &'static str {
        match self {
            Self::Title(_) => "short_name, year, developer, engine, rsx",
            Self::Firmware => "display_name, year, developer, engine",
        }
    }

    fn print_identity(&self) {
        match self {
            Self::Title(t) => t.print_identity(),
            Self::Firmware => {
                println!("    content_id   = {VSH_CONTENT_ID}");
                println!("    distribution = {VSH_DISTRIBUTION}");
                println!("    eboot        = {VSH_SELF}");
                println!("    source path  = {}", vsh_source_path());
            }
        }
    }

    fn render_stub(&self, record_path: &Path) -> String {
        match self {
            Self::Title(t) => t.render_stub(record_path),
            Self::Firmware => render_firmware_stub(),
        }
    }
}

/// Names the installed title when its own PARAM.SFO cannot supply a firmware floor.
fn floor_refusal(error: &FloorReadError, record_path: &Path) -> String {
    match error {
        FloorReadError::Read { sfo, source } => format!(
            "read {}: {source}; the stub's system_ver is the PS3_SYSTEM_VER this table states, so \
             the installed tree must be present under the store root (--vfs-root names it)",
            sfo.display(),
        ),
        // Use the recorded digest to verify that the PARAM.SFO belongs to this install.
        FloorReadError::DigestMismatch {
            sfo,
            found,
            recorded,
        } => format!(
            "{}: SHA-256 {} is not the {} that {} recorded for it; the tree under the \
             store root is not the one the record describes, so its {PS3_SYSTEM_VER_KEY} \
             is not this record's floor (--vfs-root names the store root)",
            sfo.display(),
            found.to_hex(),
            recorded.to_hex(),
            record_path.display()
        ),
        FloorReadError::Parse { sfo, source } => format!("{}: {source}", sfo.display()),
        FloorReadError::NoSystemVer { sfo } => format!(
            "{}: no {PS3_SYSTEM_VER_KEY} string; the stub's system_ver has nothing to derive from",
            sfo.display()
        ),
        FloorReadError::Shape { sfo, source } => format!("{}: {source}", sfo.display()),
    }
}

/// The PARAM.SFO / install-derived fields of a title manifest.
struct TitleFields {
    content_id: String,
    display_name: String,
    distribution: String,
    eboot_candidate: String,
    rap_filename: Option<String>,
    /// The floor as a firmware version key, from
    /// [`cellgov_install::store::base_system_ver`].
    system_ver: String,
}

impl TitleFields {
    fn from_record(record: &InstallRecord, title: &TitleRecord, system_ver: String) -> Self {
        // The manifest's `content_id` directory key holds the title ID.
        let dir_key = title.title_id.clone();
        let eboot_candidate = record
            .files
            .keys()
            .find(|p| p.ends_with("EBOOT.BIN"))
            .and_then(|p| p.rsplit('/').next())
            .map_or_else(
                || {
                    // Older v3 records can omit `[files]`.
                    eprintln!(
                        "gen-manifest: record for {} lists no EBOOT.BIN; \
                         eboot_candidates falls back to the conventional name",
                        title.title_id,
                    );
                    "EBOOT.BIN".to_string()
                },
                |p| p.to_string(),
            );
        // The record names the RAP the install committed; a psn-hdd
        // record carrying none is a title that consumes none, since only
        // network/local licenses do (`game_install::rap_consumed`).
        let rap_filename = record.rap.as_ref().map(|r| r.filename.clone());
        Self {
            content_id: dir_key,
            display_name: title.title.clone(),
            distribution: title.distribution.clone(),
            eboot_candidate,
            rap_filename,
            system_ver,
        }
    }

    fn print_identity(&self) {
        println!("    content_id   = {}", self.content_id);
        println!("    display_name = {}", self.display_name);
        println!("    distribution = {}", self.distribution);
        println!("    eboot        = {}", self.eboot_candidate);
        println!(
            "    rap_filename = {}",
            self.rap_filename.as_deref().unwrap_or("(none)")
        );
        println!("    system_ver   = {}", self.system_ver);
    }

    fn render_stub(&self, record_path: &Path) -> String {
        let mut s = String::new();
        s.push_str(&format!(
            "# Generated by `cellgov dev gen-manifest` from {}.\n",
            record_path.display()
        ));
        s.push_str(&format!(
            "# Curated fields below are placeholders -- fill them in. The\n\
             # generated fields (content_id, display_name, eboot_candidates,\n\
             # distribution, rap_filename, system_ver) come from the install /\n\
             # PARAM.SFO. system_ver is the floor the title's own PARAM.SFO\n\
             # states; the headline row is measured at firmware\n\
             # {REFERENCE_FIRMWARE}, whatever the floor.\n\n",
        ));
        s.push_str("[title]\n");
        s.push_str(&format!(
            "content_id = \"{}\"\n",
            toml_escape(&self.content_id)
        ));
        s.push_str(&format!(
            "short_name = \"{}\"\n",
            self.content_id.to_lowercase()
        ));
        s.push_str(&format!(
            "display_name = \"{}\"\n",
            toml_escape(&self.display_name)
        ));
        s.push_str(&format!(
            "eboot_candidates = [\"{}\"]\n",
            toml_escape(&self.eboot_candidate)
        ));
        s.push_str("year = 0\n");
        s.push_str("developer = \"FILLME\"\n");
        s.push_str("engine = \"FILLME\"\n");
        s.push_str(&format!(
            "distribution = \"{}\"\n",
            toml_escape(&self.distribution)
        ));
        if let Some(rap) = &self.rap_filename {
            s.push_str(&format!("rap_filename = \"{}\"\n", toml_escape(rap)));
        }
        s.push_str(&format!(
            "system_ver = \"{}\"\n",
            toml_escape(&self.system_ver)
        ));
        // The loader defaults to HDD. Disc titles need an explicit source.
        if self.distribution == DISC_DISTRIBUTION {
            s.push_str("\n[source]\nkind = \"disc\"\n");
        }
        s.push_str("\n[checkpoint]\nkind = \"process-exit\"\n");
        s.push_str("\n[rsx]\nmirror = false\nconsume = false\n");
        s
    }
}

/// Renders the system software's stub without selecting a firmware version.
fn render_firmware_stub() -> String {
    format!(
        "# Generated by `cellgov dev gen-manifest` from a firmware install record.\n\
         # Curated fields below are placeholders -- fill them in. Of the\n\
         # generated fields, content_id and short_name key the registry;\n\
         # eboot_candidates, distribution and source are where a firmware\n\
         # tree puts the system software, the same in every version.\n\
         \n\
         [title]\n\
         content_id = \"{VSH_CONTENT_ID}\"\n\
         short_name = \"{short_name}\"\n\
         display_name = \"FILLME\"\n\
         eboot_candidates = [\"{VSH_SELF}\"]\n\
         year = 0\n\
         developer = \"FILLME\"\n\
         engine = \"FILLME\"\n\
         distribution = \"{VSH_DISTRIBUTION}\"\n\
         \n\
         [source]\n\
         kind = \"firmware-exec\"\n\
         path = \"{source_path}\"\n\
         \n\
         [checkpoint]\n\
         kind = \"process-exit\"\n\
         \n\
         [rsx]\n\
         mirror = false\n\
         consume = false\n",
        short_name = VSH_CONTENT_ID.to_lowercase(),
        source_path = vsh_source_path(),
    )
}

#[cfg(test)]
#[path = "tests/gen_manifest_tests.rs"]
mod tests;
