//! Shared test helpers for `Lv2Host` dispatch tests.

use std::borrow::Cow;

use cellgov_effects::Effect;
use cellgov_event::UnitId;
use cellgov_mem::{ByteRange, GuestAddr, GuestMemory};
use cellgov_time::GuestTicks;

use crate::host::{Lv2Host, Lv2Runtime};
use crate::ppu_thread::PpuThreadAttrs;
use crate::request::Lv2Request;

#[derive(Clone)]
pub(crate) struct FakeRuntime {
    memory: GuestMemory,
    tick: GuestTicks,
    /// `Some(b)` forces `writable()` to return `b` regardless of
    /// the addr/len bounds check.
    writable_override: Option<bool>,
    /// Per-address `writable()` override; takes precedence over
    /// `writable_override`.
    writable_at: std::collections::BTreeMap<u64, bool>,
    /// Each SPU unit's local store, for `read_local_store`.
    local_stores: std::collections::BTreeMap<UnitId, Vec<u8>>,
}

impl FakeRuntime {
    pub(crate) fn new(size: usize) -> Self {
        Self::with_memory(GuestMemory::new(size))
    }

    pub(super) fn with_memory(mut memory: GuestMemory) -> Self {
        seed_private_cond_attr(&mut memory);
        Self {
            memory,
            tick: GuestTicks::ZERO,
            writable_override: None,
            writable_at: std::collections::BTreeMap::new(),
            local_stores: std::collections::BTreeMap::new(),
        }
    }

    /// This runtime with [`valid_mutex_attr_bytes`] committed at
    /// [`VALID_MUTEX_ATTR_PTR`].
    pub(super) fn with_valid_mutex_attr(self) -> Self {
        self.with_mutex_attr(valid_mutex_attr_bytes())
    }

    /// This runtime with `attr` committed at [`VALID_MUTEX_ATTR_PTR`].
    fn with_mutex_attr(mut self, attr: [u8; MUTEX_ATTR_SIZE]) -> Self {
        self.memory
            .apply_commit(
                ByteRange::new(
                    GuestAddr::new(VALID_MUTEX_ATTR_PTR as u64),
                    MUTEX_ATTR_SIZE as u64,
                )
                .unwrap(),
                &attr,
            )
            .unwrap();
        self
    }

    pub(super) fn with_tick(mut self, tick: GuestTicks) -> Self {
        self.tick = tick;
        self
    }

    pub(super) fn with_writable_override(mut self, value: bool) -> Self {
        self.writable_override = Some(value);
        self
    }

    pub(super) fn with_writable_at(mut self, addr: u64, value: bool) -> Self {
        self.writable_at.insert(addr, value);
        self
    }

    /// The local store of `unit`, created zeroed on first use.
    pub(super) fn local_store_mut(&mut self, unit: UnitId) -> &mut Vec<u8> {
        self.local_stores
            .entry(unit)
            .or_insert_with(|| vec![0; cellgov_ps3_abi::hw::spu::SPU_LS_SIZE])
    }
}

impl Lv2Runtime for FakeRuntime {
    fn read_committed(&self, addr: u64, len: usize) -> Option<Cow<'_, [u8]>> {
        let start = addr as usize;
        let end = start.checked_add(len)?;
        let bytes = self.memory.as_bytes();
        if end <= bytes.len() {
            Some(Cow::Borrowed(&bytes[start..end]))
        } else {
            None
        }
    }

    fn current_tick(&self) -> GuestTicks {
        self.tick
    }

    fn read_local_store(&self, unit: UnitId, lsa: u32, len: u32) -> Option<Vec<u8>> {
        let start = lsa as usize;
        self.local_stores
            .get(&unit)?
            .get(start..start + len as usize)
            .map(<[u8]>::to_vec)
    }

    fn read_committed_until(
        &self,
        addr: u64,
        max_len: usize,
        terminator: u8,
    ) -> Option<Cow<'_, [u8]>> {
        let bytes = self.memory.as_bytes();
        let start = addr as usize;
        let end = start.checked_add(max_len)?.min(bytes.len());
        if start >= bytes.len() {
            return None;
        }
        let window = &bytes[start..end];
        let nul_pos = window.iter().position(|&b| b == terminator)?;
        Some(Cow::Borrowed(&window[..nul_pos]))
    }

    fn committed_overlap_end(&self, addr: u64, size: u64) -> Option<u64> {
        if size == 0 {
            return None;
        }
        // Same answer as the runtime's `MemoryView`: a window running
        // past the address space cannot be claimed, so it reports as
        // occupied rather than free.
        let Some(end) = addr.checked_add(size) else {
            return Some(u64::MAX);
        };
        self.memory
            .regions()
            .filter(|r| {
                let r_end = r.base() + r.size();
                r.base() < end && addr < r_end
            })
            .map(|r| r.base() + r.size())
            .max()
    }

    fn writable(&self, addr: u64, len: usize) -> bool {
        if let Some(&per_addr) = self.writable_at.get(&addr) {
            return per_addr;
        }
        if let Some(forced) = self.writable_override {
            return forced;
        }
        let Some(end) = (addr).checked_add(len as u64) else {
            return false;
        };
        let bytes = self.memory.as_bytes();
        end <= bytes.len() as u64
    }
}

/// Extract the big-endian u32 payload from a `SharedWriteIntent`.
pub(super) fn extract_write_u32(effect: &Effect) -> u32 {
    match effect {
        Effect::SharedWriteIntent { bytes, .. } => {
            let b = bytes.bytes();
            assert_eq!(b.len(), 4);
            u32::from_be_bytes([b[0], b[1], b[2], b[3]])
        }
        other => panic!("expected SharedWriteIntent, got {other:?}"),
    }
}

/// Reserve the whole mmapper window through 330 as 256 MiB areas of
/// 64 KiB pages, so a 334 or 337 at any 64 KiB boundary of
/// `[MMAPPER_REGION_START, MMAPPER_REGION_END)` has an area to land in.
pub(super) fn reserve_mmapper_areas(host: &mut Lv2Host, rt: &FakeRuntime) {
    let areas = (Lv2Host::MMAPPER_REGION_END - Lv2Host::MMAPPER_REGION_START) / 0x1000_0000;
    for _ in 0..areas {
        let d = host.dispatch(
            crate::request::Lv2Request::Unsupported {
                number: 330,
                args: [0x1000_0000, 0x200, 0x1000_0000, 0x900, 0, 0, 0, 0],
            },
            UnitId::new(0),
            rt,
        );
        assert!(
            matches!(d, crate::dispatch::Lv2Dispatch::Immediate { code: 0, .. }),
            "330 failed: {d:?}"
        );
    }
}

pub(super) fn seed_primary_ppu(host: &mut Lv2Host, unit_id: UnitId) {
    host.seed_primary_ppu_thread(
        unit_id,
        PpuThreadAttrs {
            entry: 0,
            arg: 0,
            stack_base: 0,
            stack_size: 0,
            priority: 0,
            tls_base: 0,
        },
    );
}

/// Address where [`fake_runtime_with_valid_sync_attr`] seeds a
/// fully-initialized `sys_*_attribute_t` so create dispatches accept
/// the pointer.
pub(super) const VALID_SYNC_ATTR_PTR: u32 = 0x800;

/// Bytes of a `sys_semaphore_attribute_t` / `sys_event_flag_attribute_t`.
pub(super) const SYNC_ATTR_SIZE: usize =
    cellgov_ps3_abi::lv2::sync::semaphore_attribute::SIZE as usize;

/// One `sys_*_attribute_t` that both create dispatches accept:
/// protocol = SYS_SYNC_FIFO, pshared = SYS_SYNC_NOT_PROCESS_SHARED,
/// type = SYS_SYNC_WAITER_MULTIPLE, and a zeroed name.
///
/// The semaphore holds padding where the event flag holds `type`, so
/// one block with both fields set satisfies both create dispatches.
pub(super) fn valid_sync_attr_bytes() -> [u8; SYNC_ATTR_SIZE] {
    use cellgov_ps3_abi::lv2::sync::{
        event_flag_attribute, semaphore_attribute, SYS_SYNC_FIFO, SYS_SYNC_NOT_PROCESS_SHARED,
        SYS_SYNC_WAITER_MULTIPLE,
    };
    // The one protocol and pshared writes serve both create dispatches
    // only while the two structs agree on the offsets of the fields.
    const _: () =
        assert!(semaphore_attribute::PROTOCOL_OFFSET == event_flag_attribute::PROTOCOL_OFFSET);
    const _: () =
        assert!(semaphore_attribute::PSHARED_OFFSET == event_flag_attribute::PSHARED_OFFSET);
    const _: () = assert!(semaphore_attribute::SIZE == event_flag_attribute::SIZE);
    let mut attr = [0u8; SYNC_ATTR_SIZE];
    let protocol = semaphore_attribute::PROTOCOL_OFFSET;
    attr[protocol..protocol + 4].copy_from_slice(&SYS_SYNC_FIFO.to_be_bytes());
    let pshared = semaphore_attribute::PSHARED_OFFSET;
    attr[pshared..pshared + 4].copy_from_slice(&SYS_SYNC_NOT_PROCESS_SHARED.to_be_bytes());
    let kind = event_flag_attribute::TYPE_OFFSET;
    attr[kind..kind + 4].copy_from_slice(&SYS_SYNC_WAITER_MULTIPLE.to_be_bytes());
    attr
}

/// The payload of the frame the reference console wrote for the probe
/// `tests/micro/<subsystem>/<probe>`: the bytes after the `CGOV` magic and the
/// big-endian length, or `None` when the probe has no capture under the
/// reference profile.
///
/// The `ps3_captures` guard in `cellgov_compare` holds each committed
/// frame to its observation and provenance.
pub(super) fn console_payload(probe: &str) -> Option<Vec<u8>> {
    let path = cellgov_micro_suite::reference_capture!(probe, "cgov_frame.bin")?;
    let frame = std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    assert_eq!(&frame[0..4], b"CGOV", "frame magic");
    let len = u32::from_be_bytes(frame[4..8].try_into().expect("4 bytes")) as usize;
    assert_eq!(frame.len(), 8 + len, "one whole frame");
    Some(frame[8..].to_vec())
}

pub(super) fn payload_u32(payload: &[u8], at: usize) -> u32 {
    u32::from_be_bytes(payload[at..at + 4].try_into().expect("4 bytes"))
}

/// A readable `sys_cond_attribute_t` address for `sys_cond_create`.
/// Every [`FakeRuntime`] whose memory reaches it seeds a process-private
/// cond block there, and the block ends below `ID_PTR`-style addresses
/// at 0x100.
pub(super) const COND_ATTR_PTR: u32 = 0x70;

/// Write `SYS_SYNC_NOT_PROCESS_SHARED` to the `pshared` word at
/// [`COND_ATTR_PTR`] when `memory` maps it and the word is still zero,
/// so a test that writes its own block there keeps it.
fn seed_private_cond_attr(memory: &mut GuestMemory) {
    use cellgov_ps3_abi::lv2::sync::{cond_attribute, SYS_SYNC_NOT_PROCESS_SHARED};
    let at = u64::from(COND_ATTR_PTR) + cond_attribute::PSHARED_OFFSET as u64;
    let Some(word) = ByteRange::new(GuestAddr::new(at), 4) else {
        return;
    };
    if memory.read(word).as_deref() == Some(&[0u8; 4][..]) {
        memory
            .apply_commit(word, &SYS_SYNC_NOT_PROCESS_SHARED.to_be_bytes())
            .expect("the word reads, so it is mapped");
    }
}

/// Address where [`FakeRuntime::with_valid_mutex_attr`] seeds a
/// `sys_mutex_attribute_t` that `sys_mutex_create` accepts.
pub(super) const VALID_MUTEX_ATTR_PTR: u32 = 0x40;

/// Bytes of a `sys_mutex_attribute_t`.
pub(super) const MUTEX_ATTR_SIZE: usize =
    cellgov_ps3_abi::lv2::sync::mutex_attribute::SIZE as usize;

/// A `sys_mutex_attribute_t` of FIFO, not recursive, not
/// process-shared and not adaptive, with a zero key, flags and name.
pub(super) fn valid_mutex_attr_bytes() -> [u8; MUTEX_ATTR_SIZE] {
    use cellgov_ps3_abi::lv2::sync::{
        mutex_attribute as layout, SYS_SYNC_FIFO, SYS_SYNC_NOT_ADAPTIVE,
        SYS_SYNC_NOT_PROCESS_SHARED, SYS_SYNC_NOT_RECURSIVE,
    };
    let mut attr = [0u8; MUTEX_ATTR_SIZE];
    for (off, word) in [
        (layout::PROTOCOL_OFFSET, SYS_SYNC_FIFO),
        (layout::RECURSIVE_OFFSET, SYS_SYNC_NOT_RECURSIVE),
        (layout::PSHARED_OFFSET, SYS_SYNC_NOT_PROCESS_SHARED),
        (layout::ADAPTIVE_OFFSET, SYS_SYNC_NOT_ADAPTIVE),
    ] {
        attr[off..off + 4].copy_from_slice(&word.to_be_bytes());
    }
    attr
}

/// Build a `FakeRuntime` whose guest memory carries
/// [`valid_sync_attr_bytes`] at [`VALID_SYNC_ATTR_PTR`].
pub(super) fn fake_runtime_with_valid_sync_attr(size: usize) -> FakeRuntime {
    let mut mem = GuestMemory::new(size);
    mem.apply_commit(
        ByteRange::new(
            GuestAddr::new(VALID_SYNC_ATTR_PTR as u64),
            SYNC_ATTR_SIZE as u64,
        )
        .unwrap(),
        &valid_sync_attr_bytes(),
    )
    .unwrap();
    FakeRuntime::with_memory(mem)
}

pub(super) fn primary_attrs() -> PpuThreadAttrs {
    PpuThreadAttrs {
        entry: 0x10_0000,
        arg: 0,
        stack_base: 0xD000_0000,
        stack_size: 0x10000,
        priority: 1000,
        tls_base: 0x0020_0000,
    }
}

/// Lay out the two-step indirection that `_sys_ppu_thread_create`
/// expects in guest memory: a `ppu_thread_param_t` at `param_addr`
/// whose first u32 addresses an OPD planted 8 bytes after it, and
/// that OPD's `{ code, toc }` pair as 4-byte BE u32s each.
///
/// # Panics
///
/// Panics if `param_addr + 8` overflows `u32` or if `param_addr +
/// 16` exceeds the 0x1_0000-byte arena.
pub(super) fn opd_runtime(param_addr: u32, entry_code: u32, entry_toc: u32) -> FakeRuntime {
    opd_runtime_with_tls(param_addr, entry_code, entry_toc, 0)
}

pub(super) fn opd_runtime_with_tls(
    param_addr: u32,
    entry_code: u32,
    entry_toc: u32,
    tls: u32,
) -> FakeRuntime {
    let mut mem = GuestMemory::new(0x1_0000);
    let opd_addr = param_addr
        .checked_add(8)
        .expect("opd_runtime: param_addr + 8 must fit in u32");
    assert!(
        opd_addr.checked_add(8).is_some_and(|end| end <= 0x1_0000),
        "opd_runtime: OPD region [{opd_addr:#x}, {opd_addr:#x}+8) must stay within the \
         0x1_0000-byte arena; pick a smaller param_addr"
    );

    let mut param_bytes = [0u8; 8];
    param_bytes[0..4].copy_from_slice(&opd_addr.to_be_bytes());
    param_bytes[4..8].copy_from_slice(&tls.to_be_bytes());
    let param_range = ByteRange::new(GuestAddr::new(param_addr as u64), 8).unwrap();
    mem.apply_commit(param_range, &param_bytes).unwrap();

    let mut opd_bytes = [0u8; 8];
    opd_bytes[0..4].copy_from_slice(&entry_code.to_be_bytes());
    opd_bytes[4..8].copy_from_slice(&entry_toc.to_be_bytes());
    let opd_range = ByteRange::new(GuestAddr::new(opd_addr as u64), 8).unwrap();
    mem.apply_commit(opd_range, &opd_bytes).unwrap();

    FakeRuntime::with_memory(mem)
}

/// Create a LOCAL event port and connect it to `queue_id`, returning
/// the port id. Sends resolve through the binding, so a test that
/// wants delivery needs a connected port rather than a bare queue id.
pub(super) fn connected_port(
    host: &mut Lv2Host,
    rt: &FakeRuntime,
    src: UnitId,
    queue_id: u32,
) -> u32 {
    let created = host.dispatch(
        Lv2Request::EventPortCreate {
            id_ptr: 0x180,
            port_type: cellgov_ps3_abi::lv2::sync::SYS_EVENT_PORT_LOCAL as u32,
            name: 0,
        },
        src,
        rt,
    );
    let port_id = match &created {
        crate::dispatch::Lv2Dispatch::Immediate {
            code: 0,
            effects: e,
        } => extract_write_u32(&e[0]),
        other => panic!("expected Immediate(0), got {other:?}"),
    };
    let connected = host.dispatch(
        Lv2Request::Unsupported {
            number: 136,
            args: [u64::from(port_id), u64::from(queue_id), 0, 0, 0, 0, 0, 0],
        },
        src,
        rt,
    );
    assert_eq!(
        connected,
        crate::dispatch::Lv2Dispatch::immediate(0),
        "connect_local must succeed"
    );
    port_id
}

pub(super) fn create_mutex_host(host: &mut Lv2Host, src: UnitId, rt: &FakeRuntime) -> u32 {
    create_mutex_from(host, src, rt.clone().with_valid_mutex_attr())
}

/// The key [`create_shared_mutex_host`] gives its mutex.
pub(super) const SHARED_MUTEX_KEY: u64 = 0x4347_4F56_0000_0001;

/// Create a process-shared mutex: [`valid_mutex_attr_bytes`] with
/// pshared `SYS_SYNC_PROCESS_SHARED`, [`SHARED_MUTEX_KEY`] and attach
/// flag 1. A process-shared cond binds only such a mutex.
pub(super) fn create_shared_mutex_host(host: &mut Lv2Host, src: UnitId, rt: &FakeRuntime) -> u32 {
    use cellgov_ps3_abi::lv2::sync::{mutex_attribute as layout, SYS_SYNC_PROCESS_SHARED};
    let mut attr = valid_mutex_attr_bytes();
    let pshared = layout::PSHARED_OFFSET;
    attr[pshared..pshared + 4].copy_from_slice(&SYS_SYNC_PROCESS_SHARED.to_be_bytes());
    let key = layout::IPC_KEY_OFFSET;
    attr[key..key + 8].copy_from_slice(&SHARED_MUTEX_KEY.to_be_bytes());
    let flags = layout::FLAGS_OFFSET;
    attr[flags..flags + 4].copy_from_slice(&1u32.to_be_bytes());
    create_mutex_from(host, src, rt.clone().with_mutex_attr(attr))
}

/// Create a mutex from the block `rt` holds at [`VALID_MUTEX_ATTR_PTR`].
fn create_mutex_from(host: &mut Lv2Host, src: UnitId, rt: FakeRuntime) -> u32 {
    let created = host.dispatch(
        Lv2Request::MutexCreate {
            id_ptr: 0x100,
            attr_ptr: VALID_MUTEX_ATTR_PTR,
        },
        src,
        &rt,
    );
    match &created {
        crate::dispatch::Lv2Dispatch::Immediate {
            code: 0,
            effects: e,
        } => extract_write_u32(&e[0]),
        other => panic!("expected Immediate(0), got {other:?}"),
    }
}

#[cfg(test)]
#[path = "test_support_tests.rs"]
mod tests;
