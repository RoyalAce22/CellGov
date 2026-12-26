//! HcFmNumber of a companion controller's register file, which counts the
//! frames in guest time while the controller runs.
//!
//! These parts of the count come from the specification:
//! - The number goes up by one when the controller enters USBOPERATIONAL,
//!   and the first frame then begins. The controller sends no start of
//!   frame at that time.
//! - The number goes up by one again at each frame boundary. The first
//!   boundary is one whole frame after the start.
//! - A frame has FrameInterval plus 1 bit times of 12 MHz.
//! - The number wraps from FFFFh to 0.
//!
//! CellGov chose two parts, because no source gives them:
//! - The controller enters USBOPERATIONAL at the commit of the start store,
//!   and leaves it at the commit of the store that sets USBRESET.
//! - The bit clock follows guest time with no drift. On the console the
//!   controller has a clock of its own.
//!
//! [OHCI p:88 s:6.2.1] A move to USBOPERATIONAL increments FrameNumber and at the same time loads FrameRemaining with FrameInterval, and sends no SOF token.
//! [OHCI p:90 s:6.3.1] FrameNumber increments at each frame boundary, when FrameRemaining goes from 0 to FrameInterval. A frame of FrameInterval 11,999 has 12,000 bit times.
//! [OHCI p:122 s:7.3.3] FrameNumber rolls over to 0h after ffffh.

use cellgov_mem::{RegisterTick, RegisterWord};
use cellgov_ps3_abi::hw::ohci::{
    FM_INTERVAL_FI, FM_NUMBER_FN, FM_NUMBER_FN_RESET, HCFS_USB_OPERATIONAL, HC_CONTROL_HCFS,
    HC_INTERRUPT_UE, USB_BIT_TIMES_PER_USEC,
};

use super::super::start_tick::{start_tick_words, ticks_since_start};
use super::{known_zero, CONTROL, FM_INTERVAL, FM_NUMBER, RECORD, STARTED_AT, STATUS, WORDS};

/// The guest ticks of one USB bit time.
const BIT_TIME_TICKS: u64 = cellgov_time::TICKS_PER_USEC / USB_BIT_TIMES_PER_USEC;

const _: () = assert!(BIT_TIME_TICKS * USB_BIT_TIMES_PER_USEC == cellgov_time::TICKS_PER_USEC);

/// The clock of the register file of each controller: HcFmNumber at
/// `tick`, or `None` while the controller does not run ([`frame_number`]).
pub(super) fn count_frames(words: &[RegisterWord], tick: RegisterTick) -> Option<(usize, u32)> {
    let words = <&[RegisterWord; WORDS]>::try_from(words).ok()?;
    frame_number(words, tick).map(|number| (FM_NUMBER, number))
}

/// The FrameNumber of the running controller at `tick`, or `None` when the
/// functional state is not a known USBOPERATIONAL.
///
/// The word holds the number of the first frame, which [`start_frames`]
/// sets. The result adds one for each whole frame since then. While the
/// controller runs, the rule accepts no store to HcFmInterval, so each
/// frame has the same length.
fn frame_number(words: &[RegisterWord; WORDS], tick: RegisterTick) -> Option<u32> {
    let control = words[CONTROL];
    if control.known & HC_CONTROL_HCFS != HC_CONTROL_HCFS
        || control.value & HC_CONTROL_HCFS != HCFS_USB_OPERATIONAL
    {
        return None;
    }
    let bit_times = u64::from(words[FM_INTERVAL].value & FM_INTERVAL_FI) + 1;
    let started = [words[STARTED_AT], words[STARTED_AT + 1]];
    let frames = ticks_since_start(started, tick) / (bit_times * BIT_TIME_TICKS);
    // The mask keeps 16 bits, so the cast loses none of them.
    let frames = (frames & u64::from(FM_NUMBER_FN)) as u32;
    Some((words[FM_NUMBER].value + frames) & FM_NUMBER_FN)
}

/// Begins the first frame at `tick`, the time of the start: HcFmNumber goes
/// up by one.
///
/// HcFmNumber becomes unknown when one of these holds:
/// - it is not known before the start;
/// - the length of a frame is not known;
/// - UnrecoverableError is not a known 0. The controller can then have
///   stopped.
///
/// [OHCI p:88 s:6.2.1] A move to USBOPERATIONAL increments FrameNumber.
/// [OHCI p:114 s:7.1.4] HC should not proceed with any processing or signaling before the system error that set UE has been corrected.
pub(super) fn start_frames(words: &mut [RegisterWord; WORDS], tick: RegisterTick) {
    let number = words[FM_NUMBER];
    if number.known & FM_NUMBER_FN != FM_NUMBER_FN
        || words[FM_INTERVAL].known & FM_INTERVAL_FI != FM_INTERVAL_FI
        || !known_zero(words[STATUS], HC_INTERRUPT_UE)
    {
        lose_frame_number(words);
        return;
    }
    words[FM_NUMBER].value = (number.value + 1) & FM_NUMBER_FN;
    set_started_at(words, tick);
}

/// Stops the count at `tick`, when the controller leaves USBOPERATIONAL.
/// The word then holds the number that the controller reached. An unknown
/// word stays unknown.
///
/// [OHCI p:89 s:6.2.2] FrameNumber does not increment in USBRESET.
/// [OHCI p:43 s:5.1.2.1] In USBRESET, HC keeps the content of each operational register except the Root Hub registers.
pub(super) fn stop_frames(words: &mut [RegisterWord; WORDS], tick: RegisterTick) {
    if let Some(number) = frame_number(words, tick) {
        words[FM_NUMBER].value = number & words[FM_NUMBER].known;
    }
    set_started_at(words, RegisterTick(0));
}

/// Gives HcFmNumber its value after a software reset. The controller is
/// then in USBSUSPEND, which counts no frame.
///
/// [OHCI p:112 s:7.1.3] A software reset moves HC to USBSUSPEND and resets most operational registers. The text names no exception for HcFmNumber.
/// [OHCI p:89 s:6.2.3] FrameNumber does not increment in USBSUSPEND.
pub(super) fn reset_frames(words: &mut [RegisterWord; WORDS]) {
    words[FM_NUMBER] = RegisterWord {
        value: FM_NUMBER_FN_RESET,
        known: FM_NUMBER_FN,
    };
    set_started_at(words, RegisterTick(0));
}

/// Makes HcFmNumber unknown until the next software reset. A load of it
/// then stops the run.
pub(super) fn lose_frame_number(words: &mut [RegisterWord; WORDS]) {
    words[FM_NUMBER] = RegisterWord::UNKNOWN;
    set_started_at(words, RegisterTick(0));
}

/// Keeps `tick` as the tick of the start.
fn set_started_at(words: &mut [RegisterWord; WORDS], tick: RegisterTick) {
    words[STARTED_AT..RECORD].copy_from_slice(&start_tick_words(tick));
}
