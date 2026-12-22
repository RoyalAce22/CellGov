//! Run identities for boot artifacts and comparison across runs.

use std::fmt;

use serde::{Deserialize, Serialize};

use cellgov_mem::Fnv1aHasher;
use cellgov_trace::{TraceReader, TraceRecord};

#[path = "console_identity.rs"]
mod console;

pub use console::{ConsoleIdentityOverride, ConsoleIdentityParseError};

/// Prefix of the stderr line a parent process reads to recover a child boot's identity and overrides.
pub const RUN_IDENTITY_SENTINEL: &str = "RUN_IDENTITY";

/// Which firmware answered the run.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FirmwareIdentity {
    /// Console-visible version, and the key the store files the entry
    /// under (`"4.91"`).
    pub version: String,
    /// PUP-header `image_version` as zero-padded hex.
    pub image_version: String,
    /// SHA-256 over the PUP the entry was installed from.
    pub pup_sha256: String,
}

/// The version a title tree's PARAM.SFO names, under the key it came
/// from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AppVersion {
    /// PARAM.SFO `APP_VER`.
    AppVer(String),
    /// PARAM.SFO `VERSION`, which names the version when the table has
    /// no `APP_VER`.
    SfoVersion(String),
}

impl AppVersion {
    /// The key the version came from, as the wire form spells it.
    #[must_use]
    pub fn key(&self) -> &'static str {
        match self {
            Self::AppVer(_) => "app_ver",
            Self::SfoVersion(_) => "sfo_version",
        }
    }

    /// The version string.
    #[must_use]
    pub fn value(&self) -> &str {
        match self {
            Self::AppVer(v) | Self::SfoVersion(v) => v,
        }
    }
}

impl fmt::Display for AppVersion {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} {}", self.key(), self.value())
    }
}

/// The `version` a [`GameIdentity`] names a title's base install by.
pub const BASE_VERSION: &str = "base";

/// Which of a title's installed versions the run composed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "GameIdentityWire", into = "GameIdentityWire")]
pub struct GameIdentity {
    /// The store key, and the guest directory name the title mounts
    /// under.
    pub title_id: String,
    /// The selected version, as [`Self::version_of`] spells it.
    pub version: String,
    /// The version the executable's tree names in its PARAM.SFO.
    /// `None` when the table names none.
    pub app_version: Option<AppVersion>,
}

impl GameIdentity {
    /// The `version` an identity carries for a game version as a
    /// selection names it: [`BASE_VERSION`] stays itself, and any other
    /// version is an update, spelled `update:<ver>`.
    #[must_use]
    pub fn version_of(game_ver: &str) -> String {
        if game_ver == BASE_VERSION {
            BASE_VERSION.to_string()
        } else {
            format!("update:{game_ver}")
        }
    }

    /// The version as a report prints it: the key and the value, or a
    /// note that the tree named none.
    #[must_use]
    pub fn app_version_label(&self) -> String {
        self.app_version
            .as_ref()
            .map_or_else(|| "no version key".to_string(), ToString::to_string)
    }
}

/// The wire shape of [`GameIdentity`], with the version under the key
/// its tree named it by.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct GameIdentityWire {
    title_id: String,
    version: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    app_ver: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    sfo_version: Option<String>,
}

impl From<GameIdentity> for GameIdentityWire {
    fn from(id: GameIdentity) -> Self {
        let (app_ver, sfo_version) = match id.app_version {
            Some(AppVersion::AppVer(v)) => (Some(v), None),
            Some(AppVersion::SfoVersion(v)) => (None, Some(v)),
            None => (None, None),
        };
        Self {
            title_id: id.title_id,
            version: id.version,
            app_ver,
            sfo_version,
        }
    }
}

impl TryFrom<GameIdentityWire> for GameIdentity {
    type Error = TwoVersionKeys;

    fn try_from(wire: GameIdentityWire) -> Result<Self, Self::Error> {
        let app_version = match (wire.app_ver, wire.sfo_version) {
            (Some(_), Some(_)) => return Err(TwoVersionKeys),
            (Some(v), None) => Some(AppVersion::AppVer(v)),
            (None, Some(v)) => Some(AppVersion::SfoVersion(v)),
            (None, None) => None,
        };
        Ok(Self {
            title_id: wire.title_id,
            version: wire.version,
            app_version,
        })
    }
}

/// A game identity that names its version under both keys.
#[derive(Debug, thiserror::Error)]
#[error("game identity names both app_ver and sfo_version; a tree's version comes from one key")]
pub struct TwoVersionKeys;

/// Boot options that change the instruction stream and disable the anchor check.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BootOverrides {
    /// The boot process runs no firmware module's `module_start`. A
    /// spawned child still runs its own.
    #[serde(default, skip_serializing_if = "is_false")]
    pub skip_module_start: bool,
    /// The host serves the system-class bdj.self program authority id,
    /// whatever the title's SELF names.
    #[serde(default, skip_serializing_if = "is_false")]
    pub force_system_authid: bool,
    /// The firmware module set loads at this base.
    ///
    /// Without the override, the set loads at the first 64K page past
    /// the code floor. A spawned child places its own set at the same
    /// base, under its own code floor.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prx_base: Option<u64>,
    /// The `module_start`s the boot stubs to `CELL_OK` run their LLE
    /// path instead.
    #[serde(default, skip_serializing_if = "is_false")]
    pub disable_module_start_hle_stubs: bool,
    /// Console identity served in place of the synthetic identity.
    /// The override appears in every run artifact.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub console_identity: Option<ConsoleIdentityOverride>,
}

fn is_false(b: &bool) -> bool {
    !*b
}

impl BootOverrides {
    /// True when the run overrides nothing.
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    /// One token per override the run applies, named as the wire form
    /// names the field.
    pub fn names(&self) -> Vec<String> {
        let Self {
            skip_module_start,
            force_system_authid,
            prx_base,
            disable_module_start_hle_stubs,
            console_identity,
        } = *self;
        let mut out = Vec::new();
        if skip_module_start {
            out.push("skip_module_start".to_string());
        }
        if force_system_authid {
            out.push("force_system_authid".to_string());
        }
        if let Some(base) = prx_base {
            out.push(format!("prx_base=0x{base:x}"));
        }
        if disable_module_start_hle_stubs {
            out.push("disable_module_start_hle_stubs".to_string());
        }
        if let Some(identity) = console_identity {
            out.push(format!("console_identity={identity}"));
        }
        out
    }

    fn label(&self) -> String {
        if self.is_empty() {
            "no boot overrides".to_string()
        } else {
            format!("boot overrides {}", self.names().join(" "))
        }
    }
}

/// Firmware and title identity with the boot overrides for one run.
///
/// Missing store entries leave the corresponding identity fields absent.
/// Older artifacts can omit both fields.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RunIdentity {
    /// `None` for a run with no managed firmware.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub firmware: Option<FirmwareIdentity>,
    /// `None` for a title with no store entry.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub game: Option<GameIdentity>,
    /// Overrides that the boot reads and records as part of its identity.
    #[serde(default, skip_serializing_if = "BootOverrides::is_empty")]
    pub overrides: BootOverrides,
}

impl RunIdentity {
    /// True when the identity names nothing, which is how an artifact
    /// written before versioning reads.
    pub fn is_empty(&self) -> bool {
        self.firmware.is_none() && self.game.is_none() && self.overrides.is_empty()
    }

    /// Fingerprint of the firmware half; 0 when it is absent.
    pub fn firmware_fingerprint(&self) -> u64 {
        self.firmware.as_ref().map_or(0, |f| {
            fingerprint(&[&f.version, &f.image_version, &f.pup_sha256])
        })
    }

    /// Fingerprint of the game half; 0 when it is absent.
    pub fn game_fingerprint(&self) -> u64 {
        self.game.as_ref().map_or(0, |g| {
            let (key, value) = g
                .app_version
                .as_ref()
                .map_or(("", ""), |v| (v.key(), v.value()));
            fingerprint(&[&g.title_id, &g.version, key, value])
        })
    }

    /// Fingerprint of the override set; 0 when the run overrides nothing.
    pub fn overrides_fingerprint(&self) -> u64 {
        if self.overrides.is_empty() {
            return 0;
        }
        let names = self.overrides.names();
        fingerprint(&names.iter().map(String::as_str).collect::<Vec<_>>())
    }

    /// The trace header record for this identity.
    pub fn trace_header(&self) -> TraceRecord {
        TraceRecord::RunIdentity {
            format_version: cellgov_trace::TRACE_FORMAT_VERSION,
            firmware: self.firmware_fingerprint(),
            game: self.game_fingerprint(),
            overrides: self.overrides_fingerprint(),
        }
    }

    /// One line per half in report order, then one for a non-empty override set.
    pub fn render_lines(&self) -> Vec<String> {
        let mut out = Vec::new();
        match &self.game {
            Some(g) => out.push(format!(
                "game     {} {}  ({})",
                g.title_id,
                g.version,
                g.app_version_label()
            )),
            None => out.push("game     (unidentified)".to_string()),
        }
        match &self.firmware {
            Some(f) => out.push(format!(
                "firmware {}  (image {}, pup sha256 {})",
                f.version, f.image_version, f.pup_sha256
            )),
            None => out.push("firmware (unidentified)".to_string()),
        }
        if !self.overrides.is_empty() {
            out.push(format!("override {}", self.overrides.names().join(" ")));
        }
        out
    }

    /// The `RUN_IDENTITY {json}` line a boot prints on stderr.
    ///
    /// # Errors
    ///
    /// Returns the serialization failure.
    pub fn render_sentinel_line(&self) -> Result<String, serde_json::Error> {
        Ok(format!(
            "{RUN_IDENTITY_SENTINEL} {}",
            serde_json::to_string(self)?
        ))
    }

    /// Recover the identity a child process printed.
    ///
    /// Ignores trailing whitespace on each line. Returns `Ok(None)` when
    /// no resulting line starts with the sentinel and a space.
    ///
    /// # Errors
    ///
    /// [`SentinelParseError`] when the text holds more than one
    /// sentinel line, or when the one it holds does not parse.
    pub fn parse_sentinel_lines(text: &str) -> Result<Option<Self>, SentinelParseError> {
        let mut found: Option<Self> = None;
        for line in text.lines() {
            let Some(payload) = line
                .trim_end()
                .strip_prefix(RUN_IDENTITY_SENTINEL)
                .and_then(|rest| rest.strip_prefix(' '))
            else {
                continue;
            };
            if found.is_some() {
                return Err(SentinelParseError::Repeated);
            }
            found = Some(serde_json::from_str(payload).map_err(|source| {
                SentinelParseError::Malformed {
                    line: line.to_string(),
                    source,
                }
            })?);
        }
        Ok(found)
    }
}

/// Why a `RUN_IDENTITY` line could not be read back.
#[derive(Debug, thiserror::Error)]
pub enum SentinelParseError {
    /// More than one identity prevents attribution to a single run.
    #[error("more than one {RUN_IDENTITY_SENTINEL} line")]
    Repeated,
    /// The payload after the sentinel is not a [`RunIdentity`].
    #[error("malformed {RUN_IDENTITY_SENTINEL} line {line:?}: {source}")]
    Malformed {
        /// The line as printed.
        line: String,
        /// Why the payload was refused.
        #[source]
        source: serde_json::Error,
    },
}

/// Length prefixes distinguish field boundaries in the hash input.
/// The prefixes use little-endian byte order.
fn fingerprint(fields: &[&str]) -> u64 {
    let mut h = Fnv1aHasher::new();
    for field in fields {
        h.write(&(field.len() as u64).to_le_bytes());
        h.write(field.as_bytes());
    }
    h.finish()
}

/// The header a trace stream leads with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TraceIdentity {
    /// Format version the stream was written in.
    pub format_version: u32,
    /// Fingerprint of the run's firmware half; 0 when it was absent.
    pub firmware: u64,
    /// Fingerprint of the run's game half; 0 when it was absent.
    pub game: u64,
    /// Fingerprint of the run's boot overrides; 0 when it applied none.
    pub overrides: u64,
}

impl TraceIdentity {
    /// The stream-level spelling of [`RunIdentity::is_empty`].
    fn names_nothing(self) -> bool {
        self.firmware == 0 && self.game == 0 && self.overrides == 0
    }
}

/// Read the identity from the first trace record.
///
/// Returns `None` when the first record is absent, is not a header, or fails to decode.
pub fn trace_identity(bytes: &[u8]) -> Option<TraceIdentity> {
    match TraceReader::new(bytes).next()? {
        Ok(TraceRecord::RunIdentity {
            format_version,
            firmware,
            game,
            overrides,
        }) => Some(TraceIdentity {
            format_version,
            firmware,
            game,
            overrides,
        }),
        Ok(_) | Err(_) => None,
    }
}

/// Describe differing parts of two trace identities.
///
/// A missing header or an unidentified run makes no identity claim. Format versions
/// still compare when both headers exist, even when neither identifies the run.
pub fn cross_trace_identity_warning(
    a: Option<TraceIdentity>,
    a_label: &str,
    b: Option<TraceIdentity>,
    b_label: &str,
) -> Vec<String> {
    let (Some(a_id), Some(b_id)) = (a, b) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    // The format version determines how to decode the rest of the stream.
    if a_id.format_version != b_id.format_version {
        out.push(format!(
            "WARN: cross-format comparison: {a_label} is trace format {}, {b_label} is {}. \
             The two streams were written under different record contracts.",
            a_id.format_version, b_id.format_version,
        ));
    }
    if a_id.names_nothing() || b_id.names_nothing() {
        return out;
    }
    let mut differs = Vec::new();
    if a_id.firmware != b_id.firmware {
        differs.push("firmware");
    }
    if a_id.game != b_id.game {
        differs.push("game version");
    }
    if a_id.overrides != b_id.overrides {
        differs.push("boot overrides");
    }
    if differs.is_empty() {
        return out;
    }
    out.push(format!(
        "WARN: cross-triple comparison: {a_label} and {b_label} disagree on {}. \
         A divergence between two differently-composed runs is a difference between \
         compositions until it is shown otherwise; it is not a regression.",
        differs.join(" and "),
    ));
    for (label, id) in [(a_label, a_id), (b_label, b_id)] {
        out.push(format!(
            "  {label}: firmware=0x{:016x} game=0x{:016x} overrides=0x{:016x}",
            id.firmware, id.game, id.overrides
        ));
    }
    out
}

/// Report both identities and any [`cross_identity_warning`].
/// Returns no lines when neither run has an identity.
pub fn identity_report(
    a: &RunIdentity,
    a_label: &str,
    b: &RunIdentity,
    b_label: &str,
) -> Vec<String> {
    if a.is_empty() && b.is_empty() {
        return Vec::new();
    }
    let mut out = Vec::new();
    for (id, label) in [(a, a_label), (b, b_label)] {
        out.push(format!("{label}:"));
        out.extend(id.render_lines().into_iter().map(|l| format!("  {l}")));
    }
    out.extend(cross_identity_warning(a, a_label, b, b_label));
    out
}

/// Describe differences in firmware, title, or boot overrides.
/// A comparison with an unidentified run returns no warning.
pub fn cross_identity_warning(
    a: &RunIdentity,
    a_label: &str,
    b: &RunIdentity,
    b_label: &str,
) -> Vec<String> {
    if a.is_empty() || b.is_empty() {
        return Vec::new();
    }
    let mut out = Vec::new();
    if a.firmware != b.firmware {
        out.push(format!(
            "WARN: cross-firmware comparison: {a_label} ran {}, {b_label} ran {}",
            describe_firmware(a),
            describe_firmware(b),
        ));
    }
    if a.game != b.game {
        out.push(format!(
            "WARN: cross-version comparison: {a_label} ran {}, {b_label} ran {}",
            describe_game(a),
            describe_game(b),
        ));
    }
    if a.overrides != b.overrides {
        out.push(format!(
            "WARN: cross-override comparison: {a_label} ran {}, {b_label} ran {}",
            a.overrides.label(),
            b.overrides.label(),
        ));
    }
    if !out.is_empty() {
        out.push(
            "WARN: a divergence between two differently-composed runs is a difference \
             between compositions until it is shown otherwise; it is not a regression."
                .to_string(),
        );
    }
    out
}

fn describe_firmware(id: &RunIdentity) -> String {
    id.firmware.as_ref().map_or_else(
        || "no managed firmware".to_string(),
        |f| format!("firmware {} (image {})", f.version, f.image_version),
    )
}

fn describe_game(id: &RunIdentity) -> String {
    id.game.as_ref().map_or_else(
        || "no store entry".to_string(),
        |g| format!("{} {} ({})", g.title_id, g.version, g.app_version_label()),
    )
}

#[cfg(test)]
#[path = "tests/identity_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "tests/app_version_tests.rs"]
mod app_version_tests;

#[cfg(test)]
#[path = "tests/boot_overrides_tests.rs"]
mod boot_overrides_tests;

#[cfg(test)]
#[path = "tests/identity_golden_tests.rs"]
mod identity_golden_tests;
