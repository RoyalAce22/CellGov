//! Names retired barriers for the trace without modeling their storage ordering.

/// One barrier instruction's kind.
///
/// The discriminants equal the trace's wire encoding, so a new kind goes
/// at the end of the list.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[repr(u8)]
pub enum BarrierKind {
    /// PPU `sync` (L=0), the heavyweight form.
    ///
    /// [PPC-Book2 p:26 s:3.3.3] the L field selects heavyweight sync, lwsync or ptesync.
    Sync = 0,
    /// PPU `lwsync` (sync L=1).
    Lwsync = 1,
    /// PPU `ptesync` (sync L=2).
    Ptesync = 2,
    /// PPU `sync` with the reserved L value 3.
    ///
    /// [PPC-Book2 p:26 s:3.3.3] L=3 is reserved.
    /// The reference console runs it and the process continues (`ppu_may_trap_sync_l3`).
    SyncL3 = 3,
    /// PPU `eieio`.
    ///
    /// Facts: `hw.ppu.barriers.eieio_order`.
    Eieio = 4,
    /// PPU `isync`.
    ///
    /// Facts: `hw.ppu.barriers.isync_fetch`.
    Isync = 5,
    /// SPU `sync`.
    ///
    /// Facts: `hw.spu.coherence.sync_fetch`.
    SpuSync = 6,
    /// SPU `sync.c`.
    ///
    /// Facts: `hw.spu.coherence.channel_sync`.
    SpuSyncC = 7,
    /// SPU `dsync`.
    ///
    /// Facts: `hw.spu.barriers.dsync_order`.
    SpuDsync = 8,
    /// An MFC put, get or sndsig with the fence modifier (`f`).
    ///
    /// Facts: `hw.mfc.barriers.fence_order`.
    MfcFence = 9,
    /// An MFC put, get or sndsig with the barrier modifier (`b`).
    ///
    /// Facts: `hw.mfc.barriers.tag_order`.
    MfcTagBarrier = 10,
    /// The MFC `mfcsync` command.
    ///
    /// Facts: `hw.mfc.barriers.mfcsync`.
    MfcSync = 11,
    /// The MFC `mfceieio` command.
    ///
    /// Facts: `hw.mfc.barriers.mfceieio`.
    MfcEieio = 12,
    /// The MFC `barrier` command.
    ///
    /// Facts: `hw.mfc.barriers.queue_order`.
    MfcBarrier = 13,
}

impl BarrierKind {
    /// Every kind, in discriminant order.
    pub const VARIANTS: [Self; 14] = [
        Self::Sync,
        Self::Lwsync,
        Self::Ptesync,
        Self::SyncL3,
        Self::Eieio,
        Self::Isync,
        Self::SpuSync,
        Self::SpuSyncC,
        Self::SpuDsync,
        Self::MfcFence,
        Self::MfcTagBarrier,
        Self::MfcSync,
        Self::MfcEieio,
        Self::MfcBarrier,
    ];

    /// The PPU `sync` kind for L field `l`; only the low two bits count.
    pub const fn ppu_sync(l: u8) -> Self {
        match l & 3 {
            0 => Self::Sync,
            1 => Self::Lwsync,
            2 => Self::Ptesync,
            _ => Self::SyncL3,
        }
    }
}

/// One barrier instruction a unit retired.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct RetiredBarrier {
    /// The guest address of the barrier instruction.
    pub pc: u64,
    /// Which barrier it is.
    pub kind: BarrierKind,
}
