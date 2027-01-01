//! A constructed kernel that makes program segment requests, and a
//! constructed service. No byte here comes from a firmware file.

use std::sync::Arc;

use cellgov_effects::Effect;
use cellgov_event::UnitId;
use cellgov_mem::{ByteRange, GuestAddr, GuestMemory, PageSize, Region};
use cellgov_ps3_abi::lv1::call::{
    AUTHENTICATE_PROGRAM_SEGMENT, CLEAR_SPE_INTERRUPT_STATUS, LOGICAL_SPU_GET_MFC_CONTROL,
};
use cellgov_ps3_abi::lv1::interrupt::IRQ_MASK_OFFSET;
use cellgov_time::GuestTicks;

use crate::device_interrupt::DeviceInterruptAnswer;
use crate::group::interrupt::bitmap::{IrqStateBitmapKey, IrqStateBitmapRegistration};
use crate::group::interrupt::event_port::EventReceivePort;
use crate::group::interrupt::pause::PausedThread;
use crate::group::interrupt::InterruptChange;
use crate::group::spe::segment_service::{
    SegmentRefusal, SegmentRequest, SegmentService, SegmentStart, SpePage, SpePageError, SpeTables,
};
use crate::group::spe::{shadow_storage, SegmentEvent, SpeChange, TransitionNotifier};
use crate::{
    HypercallAnswer, HypercallDisposition, HypercallRefusal, HypercallRequest, Hypervisor,
    RunningThreads, SavedMsrs,
};

/// The boot SPE of the 4.93 kernel and its class 2 outlet
/// (`GAME_OS_SPE_CALLS`).
pub(crate) const SPE: u64 = 11;
pub(crate) const OUTLET: u64 = 15;

/// A port of the kernel's boot, as the port of the SPE's notifier.
pub(crate) const PORT: u64 = 4;

/// Each constructed structure has a page of its own. An effective address
/// is the real address with bit 0 set.
pub(crate) const EA: u64 = 0x8000_0000_0000_0000;
pub(crate) const BLOCK: u64 = 0x10_0000;
pub(crate) const HEADER: u64 = 0x11_0000;
pub(crate) const QUEUE: u64 = 0x12_0000;
pub(crate) const COMMANDS: u64 = 0x13_0000;
pub(crate) const RECORD: u64 = 0x14_0000;
pub(crate) const DATA: u64 = 0x15_0000;
pub(crate) const BITMAP: u64 = 0x36_9200;

/// The destination starts 16 bytes before the end of a page, and the next
/// page of it lies at another real address; see [`search`].
pub(crate) const DESTINATION: u64 = 0x20_0FF0;
pub(crate) const FIRST_PAGE: u64 = 0x30_0000;
pub(crate) const SECOND_PAGE: u64 = 0x2F_0000;

/// The saved MSR of thread 1, which an event wakes: the kernel's, with EE
/// set.
const MSRS: SavedMsrs = SavedMsrs([None, Some(0x8000_0000_0000_8032)]);

/// The page table entry bytes of the page at real address `ra`: R, and C.
pub(crate) const fn entry_bytes(ra: u64) -> [u64; 2] {
    let page = ra >> 12;
    [0x3E_0000 + page, 0x3F_0000 + page]
}

/// A page table search over 4 KB pages.
pub(crate) fn search(
    _: &SpeTables,
    memory: &GuestMemory,
    ea: u64,
    write: bool,
) -> Result<SpePage, SpePageError> {
    if ea & EA == 0 {
        let what = "a constructed miss";
        return Err(SpePageError { what });
    }
    let page = ea & !EA & !0xFFF;
    let ra = match page {
        0x20_0000 => FIRST_PAGE,
        0x20_1000 => SECOND_PAGE,
        page => page,
    };
    let [r, c] = entry_bytes(ra);
    let clear = |at| {
        let range = ByteRange::new(GuestAddr::new(at), 1).expect("a byte");
        memory.read(range).is_some_and(|byte| byte[0] == 0)
    };
    let changed = [(r, false), (c, true)].into_iter();
    let entry_writes = changed
        .filter(|&(at, of_write)| (write || !of_write) && clear(at))
        .map(|(at, _)| (at, 1))
        .collect();
    Ok(SpePage {
        ea: EA | page,
        ra,
        len: 0x1000,
        entry_writes,
    })
}

/// A service that inverts each byte, or refuses.
#[derive(Debug, Clone, Default)]
pub(crate) struct Inverts {
    pub(crate) capability: Option<[u8; 32]>,
    pub(crate) refuses_start: Option<SegmentRefusal>,
    pub(crate) refuses_data: Option<SegmentRefusal>,
    /// Accepts another header than [`header`].
    pub(crate) any_header: bool,
}

impl SegmentService for Inverts {
    fn identity(&self) -> [u8; 32] {
        [self.capability.map_or(0, |capability| capability[0]); 32]
    }

    fn start(&self, request: &SegmentRequest) -> Result<SegmentStart, SegmentRefusal> {
        assert!(self.any_header || request.header() == header());
        assert_eq!(request.segment(), 3);
        let capability = self.capability;
        self.refuses_start
            .map_or(Ok(SegmentStart { capability }), Err)
    }

    fn plain_bytes(&self, _: &SegmentRequest, data: &[u8]) -> Result<Vec<u8>, SegmentRefusal> {
        let plain = data.iter().map(|byte| !byte).collect();
        self.refuses_data.map_or(Ok(plain), Err)
    }
}

/// The plain bytes of segment 3, and the offset in [`header`] of the
/// doubleword that gives their number.
pub(crate) const PLAIN_LEN: usize = 0x30;
pub(crate) const PLAIN_LEN_AT: usize = 0x60 + 3 * 56 + 32;

/// A SELF header that gives its own size and the number of plain bytes of
/// segment 3. The program headers are at 0x60.
pub(crate) fn header() -> Vec<u8> {
    let mut header = vec![0x5E; 0x60 + 4 * 56];
    let size = header.len() as u64;
    for (at, value) in [(16, size), (0x38, 0x60), (PLAIN_LEN_AT, PLAIN_LEN as u64)] {
        header[at..at + 8].copy_from_slice(&value.to_be_bytes());
    }
    header
}

/// The kernel, its memory and the hypervisor.
#[derive(Clone)]
pub(crate) struct World {
    pub(crate) hv: Hypervisor,
    pub(crate) memory: GuestMemory,
    pub(crate) now: GuestTicks,
}

impl World {
    /// A kernel that wrote the parameter block and the header of segment 3,
    /// with thread 1 in its wait. The outlet, the notifier's port and an
    /// unmasked plug each lead to that thread.
    pub(crate) fn new(service: Option<Inverts>) -> Self {
        let mut hv = Hypervisor::new();
        hv.set_firmware("4.93");
        hv.hold_boot_objects_below(16);
        hv.set_spe_translator(search);
        if let Some(service) = service {
            hv.set_segment_service(Arc::new(service));
        }
        let key = IrqStateBitmapKey {
            ppe_id: 1,
            thread: 1,
        };
        let object = |id, plug| EventReceivePort {
            id,
            connection: Some(key),
            plug,
        };
        for change in [
            InterruptChange::BitmapRegistered(IrqStateBitmapRegistration {
                key,
                lpar_address: BITMAP,
            }),
            InterruptChange::OutletPlugConnect(object(OUTLET, 9)),
            InterruptChange::PlugConnect(object(PORT, 10)),
            pause(),
        ] {
            hv.apply_change_unchecked(change.into());
        }
        let notifier = TransitionNotifier {
            spe: SPE,
            port: PORT,
            mask: 1,
        };
        hv.apply_change_unchecked(SpeChange::NotifierSet(notifier).into());
        let main = Region::new(0, 0x40_0000, "main", PageSize::Page4K);
        let memory = GuestMemory::from_regions(vec![main, shadow_storage()]).expect("the memory");
        let mut world = Self {
            hv,
            memory,
            now: GuestTicks::new(1_000),
        };
        world.store(BITMAP + IRQ_MASK_OFFSET, &u64::MAX.to_be_bytes());
        world.store(HEADER, &header());
        for (offset, value) in [
            (8, EA | HEADER),
            (16, EA | QUEUE),
            (24, 3),
            (32, EA | DESTINATION),
            (40, EA | RECORD),
        ] {
            world.store(BLOCK + offset, &value.to_be_bytes());
        }
        world
    }

    /// A kernel whose call started the request.
    pub(crate) fn started(service: Inverts) -> Self {
        let mut world = Self::new(Some(service));
        let answer = world.call(AUTHENTICATE_PROGRAM_SEGMENT, [SPE, EA | BLOCK, 0]);
        assert_eq!(answer.r3, 0);
        world
    }

    pub(crate) fn store(&mut self, at: u64, bytes: &[u8]) {
        let range = ByteRange::new(GuestAddr::new(at), bytes.len() as u64).expect("a range");
        self.memory.apply_commit(range, bytes).expect("a store");
    }

    pub(crate) fn load(&self, at: u64, len: u64) -> Vec<u8> {
        let range = ByteRange::new(GuestAddr::new(at), len).expect("a range");
        self.memory.read(range).expect("a load").into_owned()
    }

    fn land(&mut self, effects: &[Effect]) {
        for effect in effects {
            let Effect::SharedWriteIntent { range, bytes, .. } = effect else {
                panic!("another effect than a write");
            };
            self.store(range.start().raw(), bytes.bytes());
        }
    }

    /// The disposition of a call of thread 0, whose writes land.
    pub(crate) fn dispatch(&mut self, number: u64, inputs: [u64; 3]) -> HypercallDisposition {
        let request = HypercallRequest {
            unit: UnitId::new(1),
            number,
            inputs: [inputs[0], inputs[1], inputs[2], 0, 0, 0, 0, 0],
            pc: 0x8000_0000_0004_EED8,
            lr: 0,
            thread: Some(0),
            problem_state: false,
            tick: self.now,
            time_base: 0,
        };
        let given = self.hv.dispatch_returning(&request, &self.memory, &MSRS);
        if let HypercallDisposition::Answered(answer) = &given {
            self.land(&answer.effects.clone());
        }
        given
    }

    pub(crate) fn call(&mut self, number: u64, inputs: [u64; 3]) -> HypercallAnswer {
        match self.dispatch(number, inputs) {
            HypercallDisposition::Answered(answer) => answer,
            HypercallDisposition::Refused(refusal) => panic!("{refusal:?}"),
        }
    }

    /// Moves to the next step of the request and runs it. The writes land,
    /// and a woken thread pauses again.
    pub(crate) fn step(&mut self) -> Result<DeviceInterruptAnswer, HypercallRefusal> {
        let due = self.hv.groups().spe().segments().next_event();
        self.now = due.expect("a step that is due");
        let event = SegmentEvent {
            unit: UnitId::new(7),
            tick: self.now,
        };
        let running = RunningThreads::default();
        let answer = self
            .hv
            .step_segment_request(&event, &self.memory, &MSRS, &running)?
            .expect("a step that is due");
        self.land(&answer.effects);
        if !answer.resumed.is_empty() {
            self.hv.apply_change_unchecked(pause().into());
        }
        Ok(answer)
    }

    /// Queues `data` in the command `index`, as the kernel does: the
    /// fields, the ready halfword and then the link.
    pub(crate) fn queue(&mut self, index: u64, data: &[u8], last: bool) {
        let command = COMMANDS + index * 64;
        let at = DATA + index * 0x1000;
        self.store(at, data);
        let mut bytes = [0; 64];
        // [OFW-4.93 lv2_kernel a:0x80000000000552C4-0x8000000000055310] The kernel keeps 1 at +0 and at +18.
        bytes[3] = 1;
        bytes[18] = 1;
        bytes[4..8].copy_from_slice(&(data.len() as u32).to_be_bytes());
        bytes[8..16].copy_from_slice(&(EA | at).to_be_bytes());
        bytes[17] = 1;
        bytes[19] = if last { 0xFF } else { 0 };
        bytes[20..24].copy_from_slice(&0x1000u32.to_be_bytes());
        self.store(command, &bytes);
        let link = match index {
            0 => QUEUE,
            _ => command - 64 + 56,
        };
        self.store(link, &(EA | command).to_be_bytes());
        self.hv
            .find_segment_commands(self.now, &self.memory)
            .expect("the SPE reads its queue");
    }

    /// The mailbox word, which the kernel's handler reads before it clears
    /// the interrupt.
    pub(crate) fn take_mailbox(&mut self) -> u64 {
        let word = self.call(LOGICAL_SPU_GET_MFC_CONTROL, [SPE, 0x4000, 0]);
        let clear = self.call(CLEAR_SPE_INTERRUPT_STATUS, [SPE, 2, 1]);
        assert_eq!((word.r3, clear.r3), (0, 0));
        word.outputs().expect("r4 of the word")[0]
    }

    /// Whether the port or outlet `id` holds an event.
    pub(crate) fn pending(&self, id: u64) -> bool {
        self.hv.event_receive_ports().is_pending(id)
    }
}

pub(crate) fn pause() -> InterruptChange {
    InterruptChange::ThreadPaused(PausedThread {
        thread: 1,
        decrementer_wakes: false,
        decrementer_expiry: None,
    })
}
