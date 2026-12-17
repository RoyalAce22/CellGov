//! The LV1 repository tables: each logged kernel boot's repository reads,
//! and the one row per node that joins the node table with those reads.

use std::collections::{BTreeMap, BTreeSet};

use cellgov_lv1::{ReadBasis, RepositoryRead};
use cellgov_ps3_abi::lv1::repository::{AbsentNode, RepositoryKey, RepositoryNode, SecondValue};
use cellgov_ps3_abi::lv1::storage_registration::{mask_devices, registration};

use cellgov_lv2_archive::{self as archive, ArchiveError, PupRow, Table, NONE};

use super::spec::{REPOSITORY, REPOSITORY_READ, REPOSITORY_UNOBSERVED};

/// One logged kernel boot's reads of one key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RepositoryReadRow {
    /// Identifies the PUP whose kernel the boot ran, by SHA-256.
    pub pup_sha256: String,
    /// The partition and the raw key words of the read.
    pub key: RepositoryKey,
    /// The key words as text, from [`RepositoryKey::path`].
    pub node: String,
    /// The position of the first read of the key among the boot's reads,
    /// from 0.
    pub first: usize,
    /// The address of the first read's `sc`.
    pub pc: u64,
    /// The link register at the first read's `sc`.
    pub lr: u64,
    /// The storage devices that lv1 registers before the first read, as
    /// a device mask from
    /// [`device_mask`](cellgov_ps3_abi::lv1::storage_registration::device_mask).
    pub registered: u64,
    /// What gave the first read's answer, or why the hypervisor refused
    /// it. It is an answer exactly when `values` is `Some`.
    pub basis: ReadBasis,
    /// The r4 and r5 that CellGov's hypervisor answered the first read
    /// with, or `None` when it refused the read.
    pub values: Option<(u64, u64)>,
}

impl RepositoryReadRow {
    /// Whether CellGov's hypervisor answered the read.
    pub fn answered(&self) -> bool {
        self.values.is_some()
    }
}

/// One node CellGov's hypervisor serves.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RepositoryRow {
    /// The partition and the raw key words of the node.
    pub key: RepositoryKey,
    /// The key words as text, from [`RepositoryKey::path`].
    pub node: String,
    /// The value a read returns in r4.
    pub v1: u64,
    /// The value a read returns in r5, or `None` when the source does not
    /// observe it.
    pub v2: Option<u64>,
    /// The firmware versions CellGov serves the node's values to,
    /// ascending. The boot of each logged one reads the node. The source
    /// can be of another firmware: the psdevwiki dump is of 3.41.
    pub fw: Vec<String>,
    /// The class of the values' source.
    pub source: &'static str,
    /// The locator of the source.
    pub citation: &'static str,
    /// The part of the source that holds the values.
    pub section: Option<String>,
}

/// Why the node table and the logged reads disagree.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum RepositoryTableError {
    /// A read row names a PUP that `pup.tsv` does not hold.
    #[error("repository_read.tsv names PUP {pup_sha256}, which pup.tsv does not hold")]
    UnknownPup {
        /// The PUP the row names.
        pup_sha256: String,
    },
    /// The node table holds a node for a firmware whose logged boot does
    /// not read it.
    #[error(
        "the node table holds {key} for firmware {fw}, whose logged kernel boot does not read it"
    )]
    UnreadNode {
        /// The node.
        key: RepositoryKey,
        /// The firmware the node names.
        fw: String,
    },
    /// The absent-key table holds a key for a firmware whose logged boot
    /// does not read it.
    #[error(
        "the absent-key table holds {key} for firmware {fw}, whose logged kernel boot does not \
         read it"
    )]
    UnreadAbsentKey {
        /// The key.
        key: RepositoryKey,
        /// The firmware the entry names.
        fw: String,
    },
    /// The absent-key table holds a key that its walk does not cover, so
    /// the walk's capture does not show that the key names no node.
    #[error("the absent-key table holds {key}, which the walk of {capture} does not cover")]
    AbsentKeyOutsideWalk {
        /// The key.
        key: RepositoryKey,
        /// The ID of the capture of the walk that the entry names.
        capture: &'static str,
    },
    /// The absent-key table holds a key that lv1's storage registration
    /// writes at a firmware that the entry names.
    #[error(
        "the absent-key table holds {key} for firmware {fw}, where lv1's storage registration \
         writes it"
    )]
    RegisteredAbsentKey {
        /// The key.
        key: RepositoryKey,
        /// The firmware whose registration writes the key.
        fw: String,
    },
    /// A logged read's state disagrees with the node table: the log is
    /// stale.
    #[error(
        "repository_read.tsv logs {key} as {} for PUP {pup_sha256}, and the node table {} for \
         that PUP's firmware; re-run the logged boots",
        if *answered { "answered" } else { "refused" },
        if *answered { "holds no row for it" } else { "now serves it" }
    )]
    StaleRead {
        /// The PUP of the boot.
        pup_sha256: String,
        /// The node.
        key: RepositoryKey,
        /// Whether the log says the hypervisor answered the read.
        answered: bool,
    },
    /// A logged answer's values differ from the values that the node
    /// table, the absent-key table or the storage registration give: the
    /// log is stale.
    #[error(
        "repository_read.tsv logs {key} as answered with 0x{:016x} and 0x{:016x} for PUP {pup_sha256}, \
         and CellGov now answers it with 0x{:016x} and 0x{:016x}; re-run the logged boots",
        logged.0, logged.1, served.0, served.1
    )]
    ChangedValue {
        /// The PUP of the boot.
        pup_sha256: String,
        /// The node.
        key: RepositoryKey,
        /// The r4 and r5 that the log holds.
        logged: (u64, u64),
        /// The r4 and r5 that CellGov answers the read with now.
        served: (u64, u64),
    },
    /// A logged basis that differs from the basis the hypervisor gives
    /// the read now, while both answer or both refuse, or while the
    /// hypervisor now refuses the read at its site: the log is stale.
    #[error(
        "repository_read.tsv logs {key} as {} for PUP {pup_sha256}, and CellGov now gives it as \
         {}; re-run the logged boots",
        basis_label(*logged), basis_label(*now)
    )]
    ChangedBasis {
        /// The PUP of the boot.
        pup_sha256: String,
        /// The node.
        key: RepositoryKey,
        /// The basis that the log holds.
        logged: ReadBasis,
        /// The basis that the hypervisor gives the read now.
        now: ReadBasis,
    },
    /// A logged refusal of a node whose second value no source observes,
    /// from a read site that the node does not list.
    #[error(
        "repository_read.tsv logs {key} as refused for PUP {pup_sha256} at sc 0x{pc:016x} with \
         link register 0x{lr:016x}; no source observes the node's second value, and the node \
         lists no site there that discards it"
    )]
    RefusedAtUnlistedSite {
        /// The PUP of the boot.
        pup_sha256: String,
        /// The node.
        key: RepositoryKey,
        /// The address of the read's `sc`.
        pc: u64,
        /// The link register at the read's `sc`.
        lr: u64,
    },
}

/// Two reads of one key in one boot that disagree. One
/// `repository_read.tsv` row cannot hold both.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum MixedRepositoryRead {
    /// The hypervisor answered one read of the key and refused another.
    ///
    /// The hypervisor answers an unobserved second value at some read
    /// sites and refuses it at others.
    #[error(
        "the boot answered read {answered_at} of {key} and refused read {refused_at}; \
         repository_read.tsv holds one state per key"
    )]
    AnsweredAndRefused {
        /// The key.
        key: RepositoryKey,
        /// The position of a read of the key that the hypervisor answered.
        answered_at: usize,
        /// The position of a read of the key that the hypervisor refused.
        refused_at: usize,
    },
    /// The hypervisor answered a later read of the key with values that
    /// differ from the first answer.
    #[error(
        "the boot answered read {first_at} of {key} with 0x{:016x} and 0x{:016x} and read \
         {later_at} with 0x{:016x} and 0x{:016x}; repository_read.tsv holds one answer per key",
        first.0, first.1, later.0, later.1
    )]
    ChangedAnswer {
        /// The key.
        key: RepositoryKey,
        /// The position of the key's first read.
        first_at: usize,
        /// The position of the read whose answer differs.
        later_at: usize,
        /// The r4 and r5 of the first answer.
        first: (u64, u64),
        /// The r4 and r5 of the later answer.
        later: (u64, u64),
    },
}

/// One row per key that `reads`, one boot's reads in order, names.
///
/// Each row holds the values of the key's first read.
///
/// # Errors
///
/// Returns [`MixedRepositoryRead`] for a key that has one of these
/// pairs of reads:
/// - one answered read and one refused read;
/// - two answered reads with different values.
pub fn repository_read_rows_of(
    pup_sha256: &str,
    reads: &[RepositoryRead],
) -> Result<Vec<RepositoryReadRow>, MixedRepositoryRead> {
    let mut rows: BTreeMap<RepositoryKey, RepositoryReadRow> = BTreeMap::new();
    for (at, read) in reads.iter().enumerate() {
        let row = rows.entry(read.key).or_insert_with(|| RepositoryReadRow {
            pup_sha256: pup_sha256.to_string(),
            key: read.key,
            node: read.key.path(),
            first: at,
            pc: read.pc,
            lr: read.lr,
            registered: read.registered,
            basis: read.basis,
            values: read.values,
        });
        check_agrees(row, at, read.values)?;
    }
    Ok(rows.into_values().collect())
}

/// Checks that the read at position `at`, answered with `values`, agrees
/// with `row`, the row of the key's first read.
///
/// # Errors
///
/// Returns the [`MixedRepositoryRead`] that names the disagreement.
fn check_agrees(
    row: &RepositoryReadRow,
    at: usize,
    values: Option<(u64, u64)>,
) -> Result<(), MixedRepositoryRead> {
    match (row.values, values) {
        (Some(first), Some(later)) if first != later => Err(MixedRepositoryRead::ChangedAnswer {
            key: row.key,
            first_at: row.first,
            later_at: at,
            first,
            later,
        }),
        (Some(_), None) => Err(MixedRepositoryRead::AnsweredAndRefused {
            key: row.key,
            answered_at: row.first,
            refused_at: at,
        }),
        (None, Some(_)) => Err(MixedRepositoryRead::AnsweredAndRefused {
            key: row.key,
            answered_at: at,
            refused_at: row.first,
        }),
        _ => Ok(()),
    }
}

/// The source class of a node that lv1's storage registration writes: a
/// console capture of the writer gives its values.
const REGISTRATION_SOURCE: &str = "console";

/// The two values of the node `key` that lv1's storage registrations
/// write at the firmware `fw`, or `None` when they write no such node.
///
/// The values are the ones after lv1 registered each device of the
/// captured bus table, the state that the registration capture shows.
/// The answer is `None` at a firmware whose registration no source gives.
fn registered_values(fw: &str, key: &RepositoryKey) -> Option<(u64, u64)> {
    let registration = registration(fw)?;
    registration.node(registration.devices.iter().map(|device| device.id), key)
}

/// The two values of the node `key` at the firmware `fw` after lv1
/// registered the devices of the device mask `registered`, and the ID of
/// the console capture that shows them.
///
/// Before a device registers, a read of its nodes gets the initializer's
/// placeholders. The answer is `None` when no device of the mask is a
/// device of the registration, or at a firmware whose registration no
/// source gives.
fn written_at(
    fw: &str,
    key: &RepositoryKey,
    registered: u64,
) -> Option<((u64, u64), &'static str)> {
    let registration = registration(fw)?;
    let (values, writer) = registration.written(mask_devices(registered), key)?;
    Some((values, registration.capture(key, writer)))
}

/// Checks each entry of `absent` against its walk and the storage
/// registration.
///
/// # Errors
///
/// Returns the first [`RepositoryTableError`]:
/// - [`RepositoryTableError::AbsentKeyOutsideWalk`] for a key that the
///   entry's walk does not cover;
/// - [`RepositoryTableError::RegisteredAbsentKey`] for a key that the
///   storage registration writes at a firmware of the entry.
fn check_absent(absent: &[AbsentNode]) -> Result<(), RepositoryTableError> {
    for entry in absent {
        if !entry.walk.covers(&entry.key) {
            return Err(RepositoryTableError::AbsentKeyOutsideWalk {
                key: entry.key,
                capture: entry.walk.capture,
            });
        }
        let registered = entry
            .firmware
            .iter()
            .find(|fw| registered_values(fw, &entry.key).is_some());
        if let Some(fw) = registered {
            return Err(RepositoryTableError::RegisteredAbsentKey {
                key: entry.key,
                fw: (*fw).to_string(),
            });
        }
    }
    Ok(())
}

/// One row per node of `nodes`, and one row per node that a storage
/// registration writes and a read answered. The rows are ascending by key
/// and then by firmware.
///
/// The hypervisor answers a key of `absent` with lv1's no-node status, so
/// an answered read of that key needs no row of `nodes`.
///
/// The hypervisor answers a key that neither `nodes` nor `absent` lists
/// only after lv1's storage registration wrote it. So the hypervisor
/// answers a read of that key only when the registration of the read's
/// firmware writes the key. The row takes the values after the
/// registrations of the devices that the read logs as registered. Before
/// a device registers, those values are the initializer's placeholders. A
/// refused read of that key is a read before the first registration.
///
/// # Errors
///
/// Returns the first [`RepositoryTableError`]:
/// - an absent key that its walk does not cover;
/// - an absent key that the storage registration writes at a firmware of
///   the entry;
/// - a read row that names a PUP `pups` does not hold;
/// - a refused read of a node whose second value no source observes, from
///   a read site that the node does not list;
/// - a read whose state or basis disagrees with `nodes`, `absent` and the
///   storage registration at the read's firmware, site and registered
///   devices;
/// - an answered read whose logged values differ from the values that
///   `nodes`, `absent` and the storage registration give;
/// - an absent key that names a logged firmware whose read rows do not
///   name it;
/// - a node that names a logged firmware whose read rows do not name it.
///
/// A logged firmware is one that a row of `reads` names. A node or an
/// absent key can name another firmware, whose boot logs no read.
pub fn repository_rows(
    nodes: &[RepositoryNode],
    absent: &[AbsentNode],
    reads: &[RepositoryReadRow],
    pups: &[PupRow],
) -> Result<Vec<RepositoryRow>, RepositoryTableError> {
    check_absent(absent)?;
    let fw_of: BTreeMap<&str, &str> = pups
        .iter()
        .map(|row| (row.pup_sha256.as_str(), row.fw.as_str()))
        .collect();
    let mut read_at: BTreeSet<(RepositoryKey, &str)> = BTreeSet::new();
    let mut logged: BTreeSet<&str> = BTreeSet::new();
    let mut registered: WrittenReads = BTreeMap::new();
    for read in reads {
        let fw = fw_of.get(read.pup_sha256.as_str()).ok_or_else(|| {
            RepositoryTableError::UnknownPup {
                pup_sha256: read.pup_sha256.clone(),
            }
        })?;
        let served = nodes
            .iter()
            .find(|node| node.key == read.key && node.firmware.contains(fw));
        let shown_absent = absent
            .iter()
            .any(|absent| absent.key == read.key && absent.firmware.contains(fw));
        let by_capture = if served.is_some() || shown_absent {
            None
        } else {
            written_at(fw, &read.key, read.registered)
        };
        let written = by_capture.map(|(values, _)| values);
        check_basis(read, basis_now(read, fw, served, shown_absent, written))?;
        let now = answer_of(served, written);
        if let Some(logged) = read.values.filter(|logged| *logged != now) {
            return Err(RepositoryTableError::ChangedValue {
                pup_sha256: read.pup_sha256.clone(),
                key: read.key,
                logged,
                served: now,
            });
        }
        if let (true, Some((values, capture))) = (read.answered(), by_capture) {
            registered
                .entry((read.key, values, capture))
                .or_default()
                .insert(fw);
        }
        read_at.insert((read.key, fw));
        logged.insert(fw);
    }
    let unread =
        |key: RepositoryKey, fw: &&str| logged.contains(fw) && !read_at.contains(&(key, *fw));
    let unread_absent = absent.iter().find_map(|absent| {
        absent
            .firmware
            .iter()
            .find(|fw| unread(absent.key, fw))
            .map(|fw| (absent.key, fw))
    });
    if let Some((key, fw)) = unread_absent {
        return Err(RepositoryTableError::UnreadAbsentKey {
            key,
            fw: (*fw).to_string(),
        });
    }
    let mut rows = Vec::with_capacity(nodes.len());
    for node in nodes {
        if let Some(fw) = node.firmware.iter().find(|fw| unread(node.key, fw)) {
            return Err(RepositoryTableError::UnreadNode {
                key: node.key,
                fw: (*fw).to_string(),
            });
        }
        rows.push(RepositoryRow {
            key: node.key,
            node: node.key.path(),
            v1: node.v1,
            v2: match node.v2 {
                SecondValue::Given(v2) => Some(v2),
                SecondValue::Unobserved { .. } => None,
            },
            fw: node.firmware.iter().map(|fw| (*fw).to_string()).collect(),
            source: node.source.class(),
            citation: node.source.citation(),
            section: node.source.section(),
        });
    }
    rows.extend(registration_rows(registered));
    rows.sort_by(|a, b| (a.key, &a.fw).cmp(&(b.key, &b.fw)));
    Ok(rows)
}

/// The basis that CellGov's hypervisor gives `read` at the firmware `fw`
/// now.
///
/// The hypervisor takes the first of these that holds:
/// - `served`, the node that `nodes` serves: [`ReadBasis::Node`] for a
///   given second value, and otherwise [`ReadBasis::Site`] or
///   [`ReadBasis::UnlistedSite`] by the read's site;
/// - `shown_absent`, a key of `absent`: [`ReadBasis::Absent`];
/// - `written`, the values of the storage registration after the
///   registrations of the devices that the read logs:
///   [`ReadBasis::Registration`];
/// - else [`ReadBasis::Unsourced`].
///
/// The answer for a logged [`ReadBasis::ReturnRefused`] is the basis of
/// the hypervisor's answer before lv1's return path refused the call.
fn basis_now(
    read: &RepositoryReadRow,
    fw: &str,
    served: Option<&RepositoryNode>,
    shown_absent: bool,
    written: Option<(u64, u64)>,
) -> ReadBasis {
    if let Some(node) = served {
        return match node.v2 {
            SecondValue::Given(_) => ReadBasis::Node,
            SecondValue::Unobserved { .. } if node.v2.at(fw, read.pc, read.lr).is_some() => {
                ReadBasis::Site
            }
            SecondValue::Unobserved { .. } => ReadBasis::UnlistedSite,
        };
    }
    if shown_absent {
        return ReadBasis::Absent;
    }
    match written {
        Some(_) => ReadBasis::Registration,
        None => ReadBasis::Unsourced,
    }
}

/// Checks the logged basis of `read` against `now`, the basis that the
/// hypervisor gives the read now.
///
/// # Errors
///
/// Returns the first [`RepositoryTableError`]:
/// - [`RepositoryTableError::RefusedAtUnlistedSite`] for a site refusal
///   that the hypervisor still makes;
/// - [`RepositoryTableError::StaleRead`] for a read that the hypervisor
///   now answers, or now refuses for want of a source;
/// - [`RepositoryTableError::ChangedBasis`] for any other change of basis.
///
/// A logged [`ReadBasis::ReturnRefused`] agrees with any `now` that
/// answers: the node table cannot show the return path's refusal.
fn check_basis(read: &RepositoryReadRow, now: ReadBasis) -> Result<(), RepositoryTableError> {
    if read.basis == ReadBasis::ReturnRefused && now.answered() {
        return Ok(());
    }
    if (read.basis, now) == (ReadBasis::UnlistedSite, ReadBasis::UnlistedSite) {
        return Err(RepositoryTableError::RefusedAtUnlistedSite {
            pup_sha256: read.pup_sha256.clone(),
            key: read.key,
            pc: read.pc,
            lr: read.lr,
        });
    }
    if read.basis == now {
        return Ok(());
    }
    if read.answered() != now.answered() && now != ReadBasis::UnlistedSite {
        return Err(RepositoryTableError::StaleRead {
            pup_sha256: read.pup_sha256.clone(),
            key: read.key,
            answered: read.answered(),
        });
    }
    Err(RepositoryTableError::ChangedBasis {
        pup_sha256: read.pup_sha256.clone(),
        key: read.key,
        logged: read.basis,
        now,
    })
}

/// The r4 and r5 that the hypervisor answers a read of a key with, when
/// it answers.
///
/// The answer takes these values:
/// - the values of `served`, the node that `nodes` serves, with 0 for a
///   second value no source observes: the hypervisor answers that node
///   only at a site that discards r5, and gives r5 0 there;
/// - `written`, the values of the storage registration, when no node is
///   served;
/// - 0 and 0 for an absent key.
fn answer_of(served: Option<&RepositoryNode>, written: Option<(u64, u64)>) -> (u64, u64) {
    match served {
        Some(node) => (
            node.v1,
            match node.v2 {
                SecondValue::Given(v2) => v2,
                SecondValue::Unobserved { .. } => 0,
            },
        ),
        None => written.unwrap_or((0, 0)),
    }
}

/// The firmware of the answered reads of each node, value pair and capture
/// of lv1's storage registration.
type WrittenReads<'a> = BTreeMap<(RepositoryKey, (u64, u64), &'static str), BTreeSet<&'a str>>;

/// One row for each node, value pair and capture of lv1's storage
/// registration, with the firmware whose answered reads gave it.
fn registration_rows(registered: WrittenReads<'_>) -> impl Iterator<Item = RepositoryRow> + '_ {
    registered
        .into_iter()
        .map(|((key, (v1, v2), citation), firmware)| RepositoryRow {
            key,
            node: key.path(),
            v1,
            v2: Some(v2),
            fw: firmware.into_iter().map(str::to_string).collect(),
            source: REGISTRATION_SOURCE,
            citation,
            section: None,
        })
}

fn hex(value: u64) -> String {
    format!("{value:#018x}")
}

fn key_cells(key: &RepositoryKey) -> [String; 5] {
    [
        hex(key.lpar),
        hex(key.n1),
        hex(key.n2),
        hex(key.n3),
        hex(key.n4),
    ]
}

/// Every basis, in the order of
/// [`REPOSITORY_READ_BASES`](super::spec::REPOSITORY_READ_BASES).
const BASES: [ReadBasis; 7] = [
    ReadBasis::Node,
    ReadBasis::Site,
    ReadBasis::Absent,
    ReadBasis::Registration,
    ReadBasis::Unsourced,
    ReadBasis::UnlistedSite,
    ReadBasis::ReturnRefused,
];

/// The basis whose `repository_read.basis` label is `label`.
fn basis_of_label(label: &str) -> Option<ReadBasis> {
    BASES.into_iter().find(|basis| basis_label(*basis) == label)
}

/// The `repository_read.basis` label of `basis`.
fn basis_label(basis: ReadBasis) -> &'static str {
    match basis {
        ReadBasis::Node => "node",
        ReadBasis::Site => "site",
        ReadBasis::Absent => "absent",
        ReadBasis::Registration => "registration",
        ReadBasis::Unsourced => "unsourced",
        ReadBasis::UnlistedSite => "unlisted_site",
        ReadBasis::ReturnRefused => "return_refused",
    }
}

/// Renders `repository_read.tsv`, sorted by PUP and then by key.
///
/// # Errors
///
/// Returns [`ArchiveError`] when a row violates the frozen schema.
pub fn repository_read_tsv(rows: &[RepositoryReadRow]) -> Result<String, ArchiveError> {
    let mut sorted: Vec<&RepositoryReadRow> = rows.iter().collect();
    sorted.sort_by(|a, b| (&a.pup_sha256, a.key).cmp(&(&b.pup_sha256, b.key)));
    let cells: Vec<Vec<String>> = sorted
        .into_iter()
        .map(|row| {
            let mut cells = vec![row.pup_sha256.clone()];
            cells.extend(key_cells(&row.key));
            cells.push(row.node.clone());
            cells.push(row.first.to_string());
            cells.push(hex(row.pc));
            cells.push(hex(row.lr));
            cells.push(hex(row.registered));
            cells.push(
                if row.answered() {
                    "answered"
                } else {
                    "refused"
                }
                .to_string(),
            );
            cells.push(basis_label(row.basis).to_string());
            let (v1, v2) = row.values.map_or_else(
                || (NONE.to_string(), NONE.to_string()),
                |(v1, v2)| (hex(v1), hex(v2)),
            );
            cells.push(v1);
            cells.push(v2);
            cells
        })
        .collect();
    archive::render(&REPOSITORY_READ, &cells)
}

/// Renders `repository.tsv`.
///
/// # Errors
///
/// Returns [`ArchiveError`] when a row violates the frozen schema.
pub fn repository_tsv(rows: &[RepositoryRow]) -> Result<String, ArchiveError> {
    let cells: Vec<Vec<String>> = rows
        .iter()
        .map(|row| {
            let mut cells = key_cells(&row.key).to_vec();
            cells.push(row.node.clone());
            cells.push(hex(row.v1));
            cells.push(
                row.v2
                    .map_or_else(|| REPOSITORY_UNOBSERVED.to_string(), hex),
            );
            cells.push(row.fw.join(","));
            cells.push(row.source.to_string());
            cells.push(row.citation.to_string());
            cells.push(row.section.as_deref().unwrap_or(NONE).to_string());
            cells
        })
        .collect();
    archive::render(&REPOSITORY, &cells)
}

/// The typed rows of a parsed `repository_read.tsv`.
///
/// # Errors
///
/// Returns the [`archive::checked_rows`] refusal when `table` does not
/// hold the columns and the cell kinds of [`REPOSITORY_READ`].
pub fn repository_read_rows(table: &Table) -> Result<Vec<RepositoryReadRow>, ArchiveError> {
    archive::checked_rows(&REPOSITORY_READ, table)?
        .iter()
        .map(|row| {
            let hex_or_none = |index| row.optional(index)?.map(|_| row.hex64(index)).transpose();
            let (v1, v2) = (hex_or_none(13)?, hex_or_none(14)?);
            // An answered row holds both values and a refused row neither,
            // so a state that disagrees with its values is a bad state cell.
            let values = row.label(11, |state| match (state, v1, v2) {
                ("answered", Some(v1), Some(v2)) => Some(Some((v1, v2))),
                ("refused", None, None) => Some(None),
                _ => None,
            })?;
            // A basis that disagrees with the state is a bad basis cell.
            let basis = row.label(12, |label| {
                basis_of_label(label).filter(|basis| basis.answered() == values.is_some())
            })?;
            Ok(RepositoryReadRow {
                pup_sha256: row.text(0)?.to_string(),
                key: RepositoryKey {
                    lpar: row.hex64(1)?,
                    n1: row.hex64(2)?,
                    n2: row.hex64(3)?,
                    n3: row.hex64(4)?,
                    n4: row.hex64(5)?,
                },
                node: row.text(6)?.to_string(),
                first: row.integer(7)?,
                pc: row.hex64(8)?,
                lr: row.hex64(9)?,
                registered: row.hex64(10)?,
                basis,
                values,
            })
        })
        .collect()
}

/// Replaces every row of `pup_sha256` in `rows` with `fresh`, the rows of
/// one new boot of that PUP's kernel.
pub fn replace_repository_reads(
    rows: &mut Vec<RepositoryReadRow>,
    pup_sha256: &str,
    fresh: Vec<RepositoryReadRow>,
) {
    rows.retain(|row| row.pup_sha256 != pup_sha256);
    rows.extend(fresh);
}

#[cfg(test)]
#[path = "tests/repository_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "tests/repository_unobserved_tests.rs"]
mod unobserved_tests;

#[cfg(test)]
#[path = "tests/repository_absent_tests.rs"]
mod absent_tests;

#[cfg(test)]
#[path = "tests/repository_registration_tests.rs"]
mod registration_tests;

#[cfg(test)]
#[path = "tests/repository_absent_scope_tests.rs"]
mod absent_scope_tests;

#[cfg(test)]
#[path = "tests/repository_read_state_tests.rs"]
mod read_state_tests;

#[cfg(test)]
#[path = "tests/repository_read_basis_tests.rs"]
mod read_basis_tests;
