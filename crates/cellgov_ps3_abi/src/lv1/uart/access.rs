//! The authority ids that lv1's access check permits for a request to the
//! dispatcher manager.
//!
//! The dispatcher manager gives each request an access class. Before it
//! sends the request on, it asks lv1's security policy manager about the
//! partition's id, the request's authority id and the class. When the
//! answer is no, the reply holds a status alone.
//!
//! The policy manager builds its internal rules at start. It then takes
//! more rules from a policy file, which was not read. A rule can only
//! permit. So an id that an internal rule permits is always permitted, and
//! no source gives the answer for another id.
//!
//! Facts: `topic:lv1.uart.request_authority_ids`.

use crate::lv1::storage_region_acl::GAME_OS;

/// The offset of the partition's id, a big-endian doubleword, in the
/// request bytes that the dispatcher manager sends on to a service.
///
/// The dispatcher manager writes [`GAME_OS_DISPATCHER_PARTITION_ID`] there,
/// over the bytes that the partition sent
/// [OFW-4.93 lv1 a:0x5BDA54-0x5BDA78] [OFW-4.93 lv1 a:0x5C2BB8-0x5C2BE4].
/// lv1's access check takes this id
/// [OFW-4.93 lv1 a:0x5BDA54-0x5BDB18].
pub const DISPATCHER_PARTITION_ID_OFFSET: usize = 24;

/// The id of the GameOS partition in lv1's access checks.
///
/// It is also the partition's `ss.laid` value: the secure loader gives one id
/// to the dispatcher manager and to the `ss.laid` node
/// [OFW-4.93 lv1 a:0x5B7AFC-0x5B7B24].
///
/// Facts: `topic:lv1.uart.reply_partition_id`.
pub const GAME_OS_DISPATCHER_PARTITION_ID: u64 = GAME_OS;

/// The offset of the caller's authority id, a big-endian doubleword, in
/// the request bytes of each request of the 4.93 kernel
/// [OFW-4.93 lv2_kernel a:0x8000000000212fb4]
/// [OFW-4.93 lv2_kernel a:0x8000000000212eb4-0x8000000000212f60].
///
/// lv1's access check takes this id [OFW-4.93 lv1 a:0x5BDA54-0x5BDB18].
pub const DISPATCHER_AUTHORITY_OFFSET: usize = 32;

/// The authority id that the 4.93 kernel gives in the requests that it
/// makes for itself to service 0x19000 and for the EEPROM byte.
///
/// Facts: `topic:lv1.uart.request_authority_ids`.
pub const GAME_OS_KERNEL_AUTHORITY: u64 = 0x1050_0000_0300_0001;

/// One internal rule of lv1's policy manager for the GameOS partition.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AuthorityRule {
    /// The authority id of the rule.
    pub id: u64,
    /// The bits of the authority id that the check compares.
    pub mask: u64,
}

impl AuthorityRule {
    /// The rule that permits `id` alone.
    pub const fn exact(id: u64) -> Self {
        Self { id, mask: u64::MAX }
    }

    /// Whether the rule permits the authority id `authority`.
    ///
    /// The check compares the two ids under the mask of the rule
    /// [OFW-4.93 lv1 a:0x5C82F0-0x5C8350].
    pub const fn permits(self, authority: u64) -> bool {
        authority & self.mask == self.id & self.mask
    }
}

/// The authority ids that the internal rules of lv1's policy manager
/// permit for one access class.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DispatcherAccess {
    /// The class has a default rule, which permits each id.
    EachId,
    /// The class permits the ids of these rules.
    Rules(&'static [AuthorityRule]),
}

impl DispatcherAccess {
    /// Whether an internal rule permits the authority id `authority`.
    pub fn permits(self, authority: u64) -> bool {
        match self {
            Self::EachId => true,
            Self::Rules(rules) => rules.iter().any(|rule| rule.permits(authority)),
        }
    }
}

/// The internal rules of the 4.93 policy manager for request 0x19003, by
/// their order in the image.
///
/// The process of the dispatcher manager builds the rules at start
/// [OFW-4.93 lv1 a:0x5C5CB4-0x5C5D14]. The access class of the request is
/// 0x44 [OFW-4.93 lv1 a:0x5D7840-0x5D784C].
pub const DEVICE_ID_ACCESS_RULES: &[AuthorityRule] = &[
    AuthorityRule::exact(GAME_OS_KERNEL_AUTHORITY),
    AuthorityRule::exact(0x1070_0003_FF00_0001),
    AuthorityRule {
        id: 0x1070_0005_FC00_0001,
        mask: 0xFFF0_FFFF_FCFF_FFFF,
    },
];

/// The internal rules of the 4.93 policy manager for the requests 0x600B
/// and 0x600C, by their order in the image.
///
/// The process of the dispatcher manager builds the rules at start, with
/// the same ids and masks for both access classes:
/// - 0x54, the class of request 0x600B
///   [OFW-4.93 lv1 a:0x5D7370-0x5D737C]
///   [OFW-4.93 lv1 a:0x5C580C-0x5C5828] [OFW-4.93 lv1 a:0x5C58DC-0x5C58E8]
///   [OFW-4.93 lv1 a:0x5C59A8-0x5C5A8C];
/// - 0x55, the class of request 0x600C
///   [OFW-4.93 lv1 a:0x5D7380-0x5D738C]
///   [OFW-4.93 lv1 a:0x5C582C-0x5C5850] [OFW-4.93 lv1 a:0x5C58F4-0x5C5900]
///   [OFW-4.93 lv1 a:0x5C59B8-0x5C5A90].
pub const EEPROM_ACCESS_RULES: &[AuthorityRule] = &[
    AuthorityRule::exact(0x1070_0003_FF00_0001),
    AuthorityRule {
        id: 0x1070_0005_FC00_0001,
        mask: 0xFFF0_FFFF_FCFF_FFFF,
    },
    AuthorityRule {
        id: 0x1070_0003_FD00_0001,
        mask: 0xFFF0_FFFF_FEFF_FFFF,
    },
    AuthorityRule::exact(0x1070_0003_0000_0001),
    AuthorityRule::exact(GAME_OS_KERNEL_AUTHORITY),
    AuthorityRule::exact(0x1070_0005_0100_0001),
];

/// The internal rule of the 4.93 policy manager for request 0x5003.
///
/// The process of the dispatcher manager builds the rule at start
/// [OFW-4.93 lv1 a:0x5C5550-0x5C55B4]. The access class of the request is
/// 0x2A [OFW-4.93 lv1 a:0x5D7690-0x5D769C]. The kernel gives this id
/// [OFW-4.93 lv2_kernel a:0x800000000022839c-0x80000000002283b4].
pub const RANDOM_ACCESS_RULES: &[AuthorityRule] = &[AuthorityRule::exact(0x1070_0000_3100_0001)];
