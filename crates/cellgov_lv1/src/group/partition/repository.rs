//! Hypercall 91, `read_repository_node`, answered from the compiled-in
//! node table and from the nodes of lv1's storage device registrations.

use cellgov_event::UnitId;
use cellgov_ps3_abi::lv1::call::READ_REPOSITORY_NODE;
use cellgov_ps3_abi::lv1::repository::{
    lookup, lookup_absent, RepositoryKey, SecondValue, NO_NODE_R3,
};
use cellgov_ps3_abi::lv1::storage_registration::device_mask;

use crate::answer::{HypercallAnswer, HypercallDisposition, HypercallRefusal, SECOND_VALUE};
use crate::group::hypercall::Hypercall;
use crate::group::storage::device_registration::registered_node;
use crate::group::storage::StorageState;
use crate::request::HypercallRequest;

/// The hypercalls this module answers.
pub(crate) const HYPERCALLS: &[Hypercall] = &[Hypercall {
    number: READ_REPOSITORY_NODE,
    name: "read_repository_node",
    cost: None,
    handler: |request, input| {
        read_node_after_registrations(request, input.firmware, input.groups.storage())
    },
}];

/// One repository read the kernel made.
///
/// `values` is `Some` exactly when `basis` is an answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RepositoryRead {
    /// The partition and the raw key words of the read.
    pub key: RepositoryKey,
    /// The r4 and r5 of the answer, or `None` when the hypervisor refused
    /// the read. A read of an absent key answers 0 and 0.
    pub values: Option<(u64, u64)>,
    /// What gave the answer or caused the refusal.
    pub basis: ReadBasis,
    /// The unit that made the call.
    pub unit: UnitId,
    /// The address of its `sc`.
    pub pc: u64,
    /// The link register at the `sc`. With `pc`, it names the read site.
    pub lr: u64,
    /// The storage devices that lv1 registered for the partition before
    /// the read, as a device mask of
    /// [`device_mask`].
    pub registered: u64,
}

/// What gave the answer of a repository read, or why the hypervisor
/// refused it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ReadBasis {
    /// A source gives both values of the node.
    Node,
    /// No source observes the second value, and the node lists the read
    /// site as one that discards it. r5 is 0.
    Site,
    /// A walk of the whole repository shows that the key names no node.
    Absent,
    /// lv1's storage registration wrote the node.
    Registration,
    /// A refusal: no source gives the node, and no registration wrote it.
    Unsourced,
    /// A refusal: no source observes the second value, and the node does
    /// not list the read site.
    UnlistedSite,
    /// A refusal: the node table, the absent keys or a registration
    /// answered the read, and lv1's return path to the caller then
    /// refused the call.
    ReturnRefused,
}

impl ReadBasis {
    /// Whether the hypervisor answered the read.
    pub const fn answered(self) -> bool {
        !matches!(
            self,
            Self::Unsourced | Self::UnlistedSite | Self::ReturnRefused
        )
    }
}

/// The partition and the raw key words that r3 to r7 of `request` name.
fn key_of(request: &HypercallRequest) -> RepositoryKey {
    RepositoryKey {
        lpar: request.r(3),
        n1: request.r(4),
        n2: request.r(5),
        n3: request.r(6),
        n4: request.r(7),
    }
}

/// Answers the node that r3 to r7 name, after the storage device
/// registrations of `storage`.
///
/// A key that [`node_read`] refuses as unsourced gets the two values of
/// the node that a registration wrote. Each other read gets the answer
/// of [`node_read`].
pub(crate) fn read_node_after_registrations(
    request: &HypercallRequest,
    firmware: Option<&str>,
    storage: &StorageState,
) -> HypercallDisposition {
    served_read(request, firmware, storage).0
}

/// The disposition of [`read_node_after_registrations`] and its basis.
fn served_read(
    request: &HypercallRequest,
    firmware: Option<&str>,
    storage: &StorageState,
) -> (HypercallDisposition, ReadBasis) {
    let (disposition, basis) = node_read(request, firmware);
    if basis != ReadBasis::Unsourced {
        return (disposition, basis);
    }
    match registered_node(storage, firmware, &key_of(request)) {
        Some((v1, v2)) => (
            HypercallDisposition::Answered(HypercallAnswer::success([v1, v2])),
            ReadBasis::Registration,
        ),
        None => (disposition, basis),
    }
}

/// The disposition of [`node_read`].
#[cfg(test)]
pub(crate) fn read_node(
    request: &HypercallRequest,
    firmware: Option<&str>,
) -> HypercallDisposition {
    node_read(request, firmware).0
}

/// Answers the node that r3 to r7 name at the firmware version
/// `firmware`, with its two values in r4 and r5, and gives the basis of
/// the answer or the refusal.
///
/// The key compares as raw words, the partition included. A key that a
/// walk of the whole repository shows absent gets [`NO_NODE_R3`] with r4
/// and r5 cleared. The read is a refusal that names the key in these
/// cases:
/// - no source gives the node's values or its absence for `firmware`;
/// - `firmware` is `None`;
/// - the source does not observe the second value, and no site that
///   discards it has the read's firmware, `sc` and link register.
///
/// At a site that discards an unobserved second value, r5 gets 0.
fn node_read(
    request: &HypercallRequest,
    firmware: Option<&str>,
) -> (HypercallDisposition, ReadBasis) {
    let key = key_of(request);
    let Some(firmware) = firmware else {
        return unsourced(key, request);
    };
    let Some(node) = lookup(&key, firmware) else {
        if lookup_absent(&key, firmware).is_some() {
            return (
                HypercallDisposition::Answered(HypercallAnswer::lv1_status(NO_NODE_R3, [])),
                ReadBasis::Absent,
            );
        }
        return unsourced(key, request);
    };
    let answer = |v2| HypercallAnswer::success([node.v1, v2]);
    match (node.v2, node.v2.at(firmware, request.pc, request.lr)) {
        (SecondValue::Given(_), Some(v2)) => {
            (HypercallDisposition::Answered(answer(v2)), ReadBasis::Node)
        }
        (SecondValue::Unobserved { .. }, Some(v2)) => (
            HypercallDisposition::Answered(answer(v2).assuming(SECOND_VALUE)),
            ReadBasis::Site,
        ),
        (_, None) => (
            HypercallDisposition::Refused(HypercallRefusal::RepositorySecondValueUnobserved {
                key,
                unit: request.unit,
                pc: request.pc,
                lr: request.lr,
            }),
            ReadBasis::UnlistedSite,
        ),
    }
}

/// The refusal of the read of `key` that `request` made.
fn unsourced(key: RepositoryKey, request: &HypercallRequest) -> (HypercallDisposition, ReadBasis) {
    (
        HypercallDisposition::Refused(HypercallRefusal::RepositoryNode {
            key,
            unit: request.unit,
            pc: request.pc,
        }),
        ReadBasis::Unsourced,
    )
}

/// The record of the read `request` made, which the hypervisor answered
/// or refused as `disposition` says.
///
/// The basis is the one of [`read_node_after_registrations`] at
/// `firmware` after the registrations of `storage`. When that answers and
/// `disposition` is a refusal, lv1's return path refused the call, and
/// the basis is [`ReadBasis::ReturnRefused`].
pub(crate) fn read_record(
    request: &HypercallRequest,
    firmware: Option<&str>,
    storage: &StorageState,
    disposition: &HypercallDisposition,
) -> RepositoryRead {
    let (_, served) = served_read(request, firmware, storage);
    let (values, basis) = match disposition {
        HypercallDisposition::Answered(answer) => {
            (answer.outputs().map(|[v1, v2, ..]| (v1, v2)), served)
        }
        HypercallDisposition::Refused(_) if served.answered() => (None, ReadBasis::ReturnRefused),
        HypercallDisposition::Refused(_) => (None, served),
    };
    RepositoryRead {
        key: key_of(request),
        values,
        basis,
        unit: request.unit,
        pc: request.pc,
        lr: request.lr,
        registered: device_mask(storage.registered_devices()),
    }
}

#[cfg(test)]
#[path = "tests/repository_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "tests/repository_firmware_tests.rs"]
mod firmware_tests;

#[cfg(test)]
#[path = "tests/repository_reader_tests.rs"]
mod reader_tests;

#[cfg(test)]
#[path = "tests/repository_debug_support_tests.rs"]
mod debug_support_tests;

#[cfg(test)]
#[path = "tests/repository_eeprom_tests.rs"]
mod eeprom_tests;

#[cfg(test)]
#[path = "tests/capture_support.rs"]
mod capture_support;

#[cfg(test)]
#[path = "tests/console_repository_debug_support_tests.rs"]
mod console_tests;

#[cfg(test)]
#[path = "tests/console_repository_flash_ext_tests.rs"]
mod console_flash_ext_tests;

#[cfg(test)]
#[path = "tests/console_repository_hw_config_tests.rs"]
mod console_hw_config_tests;

#[cfg(test)]
#[path = "tests/console_repository_update_status_tests.rs"]
mod console_update_status_tests;

#[cfg(test)]
#[path = "tests/console_repository_bus_tests.rs"]
mod console_bus_tests;

#[cfg(test)]
#[path = "tests/console_repository_storage_bus_tests.rs"]
mod console_storage_bus_tests;

#[cfg(test)]
#[path = "tests/console_repository_storage_bus_4_tests.rs"]
mod console_storage_bus_4_tests;

#[cfg(test)]
#[path = "tests/console_repository_bus_device_tests.rs"]
mod console_bus_device_tests;

#[cfg(test)]
#[path = "tests/console_repository_device_1_tests.rs"]
mod console_device_1_tests;

#[cfg(test)]
#[path = "tests/repository_registration_tests.rs"]
mod registration_tests;

#[cfg(test)]
#[path = "tests/console_repository_registration_tests.rs"]
mod console_registration_tests;

#[cfg(test)]
#[path = "tests/repository_record_tests.rs"]
mod record_tests;
