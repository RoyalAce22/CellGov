//! Hypercall 91, `read_repository_node`, answered from the compiled-in
//! node table and from the nodes of lv1's storage device registrations.

use cellgov_event::UnitId;
use cellgov_ps3_abi::lv1::call::READ_REPOSITORY_NODE;
use cellgov_ps3_abi::lv1::repository::{
    lookup, lookup_absent, ReadSite, RepositoryKey, SecondValue, NO_NODE_R3,
};

use crate::answer::{HypercallAnswer, HypercallDisposition, HypercallRefusal};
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
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RepositoryRead {
    /// The partition and the raw key words of the read.
    pub key: RepositoryKey,
    /// The r4 and r5 of the answer, or `None` when the hypervisor refused
    /// the read. A read of an absent key answers 0 and 0.
    pub values: Option<(u64, u64)>,
    /// The unit that made the call.
    pub unit: UnitId,
    /// The address of its `sc`.
    pub pc: u64,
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
/// A key that [`read_node`] refuses as unsourced gets the two values of
/// the node that a registration wrote. Each other read gets the answer
/// of [`read_node`].
pub(crate) fn read_node_after_registrations(
    request: &HypercallRequest,
    firmware: Option<&str>,
    storage: &StorageState,
) -> HypercallDisposition {
    let disposition = read_node(request, firmware);
    if !matches!(
        disposition,
        HypercallDisposition::Refused(HypercallRefusal::RepositoryNode { .. })
    ) {
        return disposition;
    }
    match registered_node(storage, firmware, &key_of(request)) {
        Some((v1, v2)) => HypercallDisposition::Answered(HypercallAnswer::success([v1, v2])),
        None => disposition,
    }
}

/// Answers the node that r3 to r7 name at the firmware version
/// `firmware`, with its two values in r4 and r5.
///
/// The key compares as raw words, the partition included. A key that a
/// walk of the whole repository shows absent gets [`NO_NODE_R3`] with r4
/// and r5 cleared. The read is a refusal that names the key in these
/// cases:
/// - no source gives the node's values or its absence for `firmware`;
/// - `firmware` is `None`;
/// - the source does not observe the second value, and the read site is
///   not one that discards it.
///
/// At a site that discards an unobserved second value, r5 gets 0.
pub(crate) fn read_node(
    request: &HypercallRequest,
    firmware: Option<&str>,
) -> HypercallDisposition {
    let key = key_of(request);
    let Some(firmware) = firmware else {
        return unsourced(key, request);
    };
    let Some(node) = lookup(&key, firmware) else {
        if lookup_absent(&key, firmware).is_some() {
            return HypercallDisposition::Answered(HypercallAnswer::lv1_status(NO_NODE_R3, []));
        }
        return unsourced(key, request);
    };
    let site = ReadSite {
        sc: request.pc,
        lr: request.lr,
    };
    match node.v2 {
        SecondValue::Given(v2) => {
            HypercallDisposition::Answered(HypercallAnswer::success([node.v1, v2]))
        }
        SecondValue::Unobserved { discarded_by } if discarded_by.contains(&site) => {
            HypercallDisposition::Answered(HypercallAnswer::success([node.v1, 0]))
        }
        SecondValue::Unobserved { .. } => {
            HypercallDisposition::Refused(HypercallRefusal::RepositorySecondValueUnobserved {
                key,
                unit: request.unit,
                pc: request.pc,
                lr: request.lr,
            })
        }
    }
}

/// The refusal of the read of `key` that `request` made.
fn unsourced(key: RepositoryKey, request: &HypercallRequest) -> HypercallDisposition {
    HypercallDisposition::Refused(HypercallRefusal::RepositoryNode {
        key,
        unit: request.unit,
        pc: request.pc,
    })
}

/// The record of the read `request` made, which
/// [`read_node_after_registrations`] answered with `disposition`.
pub(crate) fn read_record(
    request: &HypercallRequest,
    disposition: &HypercallDisposition,
) -> RepositoryRead {
    let values = match disposition {
        HypercallDisposition::Answered(answer) => answer.outputs().map(|[v1, v2, ..]| (v1, v2)),
        HypercallDisposition::Refused(_) => None,
    };
    RepositoryRead {
        key: key_of(request),
        values,
        unit: request.unit,
        pc: request.pc,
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
