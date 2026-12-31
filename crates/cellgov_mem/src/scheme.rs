//! The commit-checkpoint hash scheme: the tag that names it, and the
//! hashed surfaces that each version of the tag covers.
//!
//! The scheme covers committed-memory, unit-status, runnable-queue and
//! sync-state hashes. When a change gives some state a new hash value under
//! one of them, move the tag's version.
//!
//! A change that adds a hashed surface does not move the version. It declares the
//! surface with [`Stamp::Pending`]. A later change moves the version once, by
//! one, and stamps every pending surface with the new version.

/// The tag that the checkpoint scheme id hashes.
pub const CHECKPOINT_TAG: &[u8] = b"cellgov-checkpoint-fnv1a/v55";

/// The version that [`CHECKPOINT_TAG`] ends with.
pub const CHECKPOINT_VERSION: u32 = tag_version(CHECKPOINT_TAG);

/// The first version that the stamped surfaces account for. Each
/// version from this one to [`CHECKPOINT_VERSION`] is the stamp of at
/// least one surface.
pub const FIRST_STAMPED_VERSION: u32 = 22;

/// The scheme version that first covers a hashed surface.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stamp {
    /// This version of [`CHECKPOINT_TAG`] covers the surface.
    Version(u32),
    /// No version covers the surface yet. The change that moves the
    /// tag's version stamps the surface with it.
    Pending,
}

/// One hashed surface: a part of the state that a checkpoint hash
/// covers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HashedSurface {
    /// What the surface holds.
    pub name: &'static str,
    /// The sync-state lane source the surface hashes under, or `None`
    /// for a surface outside the sync-state lanes.
    pub source: Option<u8>,
    /// The scheme version that first covers the surface.
    pub stamp: Stamp,
}

/// The hashed surfaces outside the hypervisor that a version from
/// [`FIRST_STAMPED_VERSION`] added, or that wait for a version. A
/// hypercall group declares each hypervisor surface itself.
pub const RUNTIME_SURFACES: &[HashedSurface] = &[
    HashedSurface {
        name: "the hypervisor's inputs that wait for a runnable clock",
        source: Some(crate::lanes::source::HELD_INPUT),
        stamp: Stamp::Version(55),
    },
    HashedSurface {
        name: "the places of the guest memory bytes whose value no source gives",
        source: None,
        stamp: Stamp::Version(54),
    },
    HashedSurface {
        name: "the register state and the written local store bytes of each physical SPU's area",
        source: Some(crate::lanes::source::SPU_AREA),
        stamp: Stamp::Version(51),
    },
    HashedSurface {
        name: "the RSX 3D class's semaphore offset register, apart from the channel class's",
        source: Some(crate::lanes::source::RSX_SEM_OFFSET),
        stamp: Stamp::Version(47),
    },
    HashedSurface {
        name: "the report DMA object handle the RSX channel last selected",
        source: Some(crate::lanes::source::RSX_CURSOR),
        stamp: Stamp::Version(46),
    },
    HashedSurface {
        name: "the waiter type of each event flag",
        source: Some(crate::lanes::source::EVENT_FLAG),
        stamp: Stamp::Version(44),
    },
    HashedSurface {
        name: "the RSX channel's flag that it executes no further method",
        source: Some(crate::lanes::source::RSX_CURSOR),
        stamp: Stamp::Version(44),
    },
    HashedSurface {
        name: "the state of each GPU context's channel that no memory holds",
        source: Some(crate::lanes::source::GPU_CHANNEL),
        stamp: Stamp::Version(55),
    },
    HashedSurface {
        name: "the FIFO words of each GPU context as memory",
        source: None,
        stamp: Stamp::Version(55),
    },
    HashedSurface {
        name: "the GPU's local memory that a partition can allocate, as one region",
        source: None,
        stamp: Stamp::Version(55),
    },
    HashedSurface {
        name: "the inputs queued for each unit's next step",
        source: Some(crate::lanes::source::PENDING_UNIT_INPUT),
        stamp: Stamp::Version(27),
    },
    HashedSurface {
        name: "the words of the device registers that the memory models",
        source: None,
        stamp: Stamp::Version(36),
    },
    HashedSurface {
        name: "the decrementer wake of each paused PPE hardware thread in the timer wakes",
        source: Some(crate::lanes::source::TIMER_WAKE),
        stamp: Stamp::Version(37),
    },
    HashedSurface {
        name: "the DMA windows that the hypervisor mapped for the devices, with their generations, and the record words of the register files",
        source: None,
        stamp: Stamp::Version(38),
    },
    HashedSurface {
        name: "the interrupt status word that each companion controller's register file adds",
        source: None,
        stamp: Stamp::Version(39),
    },
    HashedSurface {
        name: "the walk record words of each companion controller's register file",
        source: None,
        stamp: Stamp::Version(40),
    },
    HashedSurface {
        name: "the words that name the bytes each companion controller owns in guest memory",
        source: None,
        stamp: Stamp::Version(40),
    },
    HashedSurface {
        name: "the port status and control words of each EHCI controller's register file",
        source: None,
        stamp: Stamp::Version(41),
    },
    HashedSurface {
        name: "the frame index word and the tick of the start in each EHCI controller's register file",
        source: None,
        stamp: Stamp::Version(53),
    },
    HashedSurface {
        name: "the frame number word and the tick of the start in each companion controller's register file",
        source: None,
        stamp: Stamp::Version(53),
    },
    HashedSurface {
        name: "the wake order of each event flag",
        source: Some(crate::lanes::source::EVENT_FLAG),
        stamp: Stamp::Version(44),
    },
    HashedSurface {
        name: "the RSX context window's driver-info and reports blocks as two regions",
        source: None,
        stamp: Stamp::Version(45),
    },
    HashedSurface {
        name: "whether each PPE thread's partition holds a page table that the hypervisor loaded",
        source: None,
        stamp: Stamp::Version(48),
    },
    HashedSurface {
        name: "whether lv1's return or lv1's handler raised each PPE thread's external exception",
        source: None,
        stamp: Stamp::Version(50),
    },
    HashedSurface {
        name: "the DABR and the DABRX of each PPE thread",
        source: None,
        stamp: Stamp::Version(50),
    },
    HashedSurface {
        name: "the MFC_DSISR word of each physical SPU",
        source: Some(crate::lanes::source::SPU_AREA),
        stamp: Stamp::Version(52),
    },
    HashedSurface {
        name: "the SLB entries and the SLB index of each physical SPU",
        source: Some(crate::lanes::source::SPU_AREA),
        stamp: Stamp::Version(52),
    },
    HashedSurface {
        name: "the MFC proxy command parameters, the tag-group query mask, the MFC_DAR word and the start by a proxy command of each physical SPU",
        source: Some(crate::lanes::source::SPU_AREA),
        stamp: Stamp::Version(52),
    },
    HashedSurface {
        name: "the mark of each queued transfer that came through its MFC's proxy command queue",
        source: Some(crate::lanes::source::DMA_QUEUE),
        stamp: Stamp::Version(53),
    },
    HashedSurface {
        name: "the mark of each refused command that came through its MFC's proxy command queue",
        source: Some(crate::lanes::source::MFC_INVALID_COMMAND),
        stamp: Stamp::Version(53),
    },
    HashedSurface {
        name: "the start of each physical SPU by a store",
        source: Some(crate::lanes::source::SPU_AREA),
        stamp: Stamp::Version(53),
    },
    HashedSurface {
        name: "the ordering of each refused command, and its stall behind another translation fault",
        source: Some(crate::lanes::source::MFC_INVALID_COMMAND),
        stamp: Stamp::Version(53),
    },
    HashedSurface {
        name: "the privileged control word, the last multisource synchronization request and the tag-group query mask with no mark of its first store of each physical SPU",
        source: Some(crate::lanes::source::SPU_AREA),
        stamp: Stamp::Version(54),
    },
    HashedSurface {
        name: "the words of SPU_PrivCntl, SPU_LSLR and MFC_MSSync in the area of each physical SPU",
        source: None,
        stamp: Stamp::Version(54),
    },
    HashedSurface {
        name: "the channel words and the pending events of each physical SPU that no source gives",
        source: Some(crate::lanes::source::SPU_CHANNEL_SOURCE),
        stamp: Stamp::Version(54),
    },
    HashedSurface {
        name: "the last message that a load took from the outbound interrupt mailbox of each physical SPU",
        source: Some(crate::lanes::source::SPU_AREA),
        stamp: Stamp::Version(55),
    },
    HashedSurface {
        name: "the word of SPU_Out_Intr_Mbox after a load took its message in the area of each physical SPU",
        source: None,
        stamp: Stamp::Version(55),
    },
    HashedSurface {
        name: "the state of each physical SPU's area with no mark of a class whose interrupt the SPU sent",
        source: Some(crate::lanes::source::SPU_AREA),
        stamp: Stamp::Version(55),
    },
    HashedSurface {
        name: "the region of MFC_DAR in the privilege 1 area of each physical SPU",
        source: None,
        stamp: Stamp::Version(55),
    },
    HashedSurface {
        name: "the MFC proxy command parameters of each physical SPU after the high word of the address, and after the size with the tag",
        source: Some(crate::lanes::source::SPU_AREA),
        stamp: Stamp::Version(55),
    },
];

/// The decimal number at the end of `tag`, or 0 when `tag` ends with no
/// digit.
const fn tag_version(tag: &[u8]) -> u32 {
    let mut start = tag.len();
    while start > 0 && tag[start - 1].is_ascii_digit() {
        start -= 1;
    }
    let mut version = 0u32;
    let mut at = start;
    while at < tag.len() {
        version = version * 10 + (tag[at] - b'0') as u32;
        at += 1;
    }
    version
}

#[cfg(test)]
#[path = "tests/scheme_tests.rs"]
mod tests;
