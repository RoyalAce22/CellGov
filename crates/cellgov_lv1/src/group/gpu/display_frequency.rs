//! What gives the display events of the driven output: the video mode, a
//! clock, or nothing.
//!
//! An operation of `gpu_context_attribute` chooses the source. lv1 turns the
//! events on again when it sets the flip mode of a head that shows the
//! output.
//!
//! The clock has the period of the video mode, and its first event comes one
//! period after the call. When a call gives the events back to the video mode,
//! CellGov gives them at the times that they had before. No source gives this
//! phase, so it is a choice of CellGov.
//!
//! Facts: `topic:lv1.gpu.display_frequency`.

use cellgov_mem::lanes::{LaneValue, ObjectLanes};
use cellgov_ps3_abi::lv1::gpu::*;
use cellgov_time::GuestTicks;

use super::attribute::{low, OperationError, REFUSED};
use super::display_event::{no_display_event_is_due, PERIOD};
use super::{GpuChange, GpuDisplay, GpuState};
use crate::answer::UnmodelledError;
use crate::request::HypercallRequest;

/// The second display event of a head, when it has a source.
const SECOND_EVENT: UnmodelledError = UnmodelledError::new(
    "a gpu_context_attribute operation 0x108 that turns on the second display event of a head: \
     lv1 stores GPU register 0x600808, the scan position of the output, at each of these events",
);

/// A clock for the display event of an output with no video mode.
const NO_FIELD: UnmodelledError = UnmodelledError::new(
    "a gpu_context_attribute operation 0x108 that gives an output with no video mode a clock: lv1 \
     stores the field bit of GPU register 0x60014C of that output at each of its events",
);

/// A flip mode of a head whose output has a clock that is off. The mode turns
/// the clock on again, and no source shows the count that the clock then has.
const STOPPED_CLOCK: UnmodelledError = UnmodelledError::new(
    "a flip mode that turns on the clock of a display event again after operation 0x108 of \
     gpu_context_attribute turned it off",
);

/// A new source while an event of the old source is due.
const EVENT_DUE: UnmodelledError = UnmodelledError::new(
    "a gpu_context_attribute operation 0x108 that changes the source of the display events after \
     the time of an event that CellGov did not give yet: lv1 handles that event before the call",
);

/// A flip mode while a display event is due.
pub(super) const EVENT_DUE_BEFORE_MODE: UnmodelledError = UnmodelledError::new(
    "a call that sets the flip mode of a head after the time of a display event that CellGov did \
     not give yet: lv1 handles that event before the call",
);

/// What gives the display events of the driven output while they are on.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum GpuEventSource {
    /// The vertical blanks of the video mode.
    #[default]
    VideoMode,
    /// A clock, with the guest time of its next event. The time is `None`
    /// after a call turned the clock off, or when guest time cannot reach
    /// the event.
    Clock(Option<GuestTicks>),
}

/// The frequencies of the display events. The default value is the state
/// after a GPU open.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GpuDisplayFrequency {
    /// The frequency numbers of each head: of its display event, then of its
    /// second display event.
    pub numbers: [[u32; 2]; GPU_HEADS],
    /// The source of the display events of the driven output.
    pub source: GpuEventSource,
    /// Whether the display events of the driven output are on.
    pub on: bool,
    /// Whether a vertical blank came, or can have come, since lv1 last
    /// handled a display event. This value does not record every such blank:
    /// - While the partition holds a context, or a flip waits for an event, a
    ///   blank changes the value only when the video mode gives the events.
    ///   Otherwise, the time of the next video blank shows the miss.
    /// - With no context and no waiting flip, the state holds no time of the
    ///   next blank. The value is then true from the first change that can
    ///   leave a blank with no display event.
    pub blank_missed: bool,
}

impl GpuDisplayFrequency {
    /// Whether the video mode gives the display events, and they are on.
    pub(super) fn video_mode_runs(self) -> bool {
        self.on && self.source == GpuEventSource::VideoMode
    }
}

impl Default for GpuDisplayFrequency {
    fn default() -> Self {
        Self {
            numbers: [[GPU_FREQUENCY_AT_OPEN; 2]; GPU_HEADS],
            source: GpuEventSource::VideoMode,
            on: true,
            blank_missed: false,
        }
    }
}

/// Field 1 holds the two frequency numbers of each head, at the index
/// `2 * head`, plus 1 for the second event. Field 2 is 1 for a clock.
/// Fields 3 and 4 are the presence and the time of the clock's next event.
/// Field 5 is 1 while the events are on, and field 6 is 1 for a missed blank.
impl LaneValue for GpuDisplayFrequency {
    fn lanes(&self, lanes: &mut ObjectLanes) {
        for (index, &number) in (0..).zip(self.numbers.as_flattened()) {
            lanes.lane(1, index, u64::from(number));
        }
        if let GpuEventSource::Clock(next) = self.source {
            lanes.lane(2, 0, 1);
            lanes.lane(3, 0, u64::from(next.is_some()));
            lanes.lane(4, 0, next.map_or(0, GuestTicks::raw));
        }
        lanes.lane(5, 0, u64::from(self.on));
        lanes.lane(6, 0, u64::from(self.blank_missed));
    }
}

/// The first event after `tick` of a source that has an event at `event`
/// and one in each period.
fn first_after(event: GuestTicks, tick: GuestTicks) -> Option<GuestTicks> {
    let Some(late) = tick.raw().checked_sub(event.raw()) else {
        return Some(event);
    };
    let periods = late / PERIOD.raw() + 1;
    let ticks = periods.checked_mul(PERIOD.raw())?;
    event.checked_add(GuestTicks::new(ticks))
}

/// Whether a vertical blank of the driven output came, or can have come, by
/// `tick` since lv1 last handled a display event of the output.
///
/// lv1 tests a GPU counter that its display interrupt handler clears. No
/// source shows what the counter counts, so CellGov takes it to count the
/// vertical blanks.
///
/// Facts: `lv1.gpu.flips.late_interrupt`, `lv1.gpu.flips.late_counter`.
pub(super) fn blank_missed(state: &GpuState, tick: GuestTicks) -> bool {
    let frequency = state.display_frequency();
    // While the video mode gives the events, each blank is an event.
    let passed = !frequency.video_mode_runs()
        && match state.next_video_blank() {
            Some(blank) => blank <= tick,
            // After the events stop, no time can show a blank.
            None => !state.events_have_work(None),
        };
    frequency.blank_missed || passed
}

/// The changes that a display event at `tick` makes to the source of the
/// events. `head` is the head that shows the driven output, if any: lv1
/// handles the event only then [OFW-4.93 lv1 a:0x224BE8-0x224C1C].
///
/// The events stop when no later event has work. CellGov then takes as missed
/// each blank for which lv1 handles no event.
pub(super) fn after_event(
    head: Option<usize>,
    tick: GuestTicks,
    state: &GpuState,
) -> Vec<GpuChange> {
    let has_head = head.is_some();
    let old = state.display_frequency();
    let next = tick.checked_add(PERIOD);
    let mut frequency = old;
    let mut blank = match &mut frequency.source {
        GpuEventSource::VideoMode => {
            frequency.blank_missed = !has_head;
            next
        }
        GpuEventSource::Clock(event) => {
            *event = next;
            frequency.blank_missed &= !has_head;
            let blank = state.next_video_blank();
            if has_head {
                blank.and_then(|blank| first_after(blank, tick))
            } else {
                blank
            }
        }
    };
    if !state.events_have_work(head) {
        blank = None;
        frequency.blank_missed |= !old.video_mode_runs();
    }
    let set = (frequency != old).then_some(GpuChange::DisplayFrequencySet(frequency));
    [GpuChange::DisplayEventDue(blank)]
        .into_iter()
        .chain(set)
        .collect()
}

/// The changes that turn the display events of the driven output on at
/// `tick`, with the video mode as their source.
fn video_mode_on(
    mut frequency: GpuDisplayFrequency,
    tick: GuestTicks,
    state: &GpuState,
) -> Vec<GpuChange> {
    frequency.blank_missed = blank_missed(state, tick);
    let runs = state.display_frequency().video_mode_runs();
    let blank = state.next_video_blank().filter(|_| !runs);
    let blank = blank.map(|blank| GpuChange::DisplayEventDue(first_after(blank, tick)));
    frequency.source = GpuEventSource::VideoMode;
    frequency.on = true;
    let set = GpuChange::DisplayFrequencySet(frequency);
    blank.into_iter().chain([set]).collect()
}

/// Sets the frequency of one event of a head; see
/// [`GPU_ATTRIBUTE_DISPLAY_FREQUENCY`] for the registers.
///
/// # Errors
///
/// lv1 fails the call when the head, the frequency or the event is out of
/// range. The call is a refusal in these cases:
/// - lv1's handler of the new event stores a GPU register whose value no
///   source gives;
/// - the call replaces or stops a source that has an event due by its tick.
///   The runtime holds such an event back while another unit is behind it,
///   and the new source would drop it.
///
/// Facts: `topic:lv1.gpu.display_frequency`.
pub(super) fn operation(
    request: &HypercallRequest,
    state: &GpuState,
) -> Result<Vec<GpuChange>, OperationError> {
    let head = low(request.r(5)) as usize;
    let (number, event) = (low(request.r(6)), low(request.r(7)));
    let outputs = state.display().map(|display| display.outputs);
    let output = outputs.and_then(|outputs| outputs.get(head).copied());
    let has_mode = output.ok_or(REFUSED)? == GPU_DRIVEN_OUTPUT;
    if !(GPU_FREQUENCY_VIDEO_MODE..=GPU_FREQUENCY_OFF).contains(&number) {
        return Err(REFUSED);
    }
    let mut frequency = state.display_frequency();
    match event {
        1 => frequency.numbers[head][0] = number,
        2 => frequency.numbers[head][1] = number,
        _ => return Err(REFUSED),
    }
    // An output with no video mode has no vertical blank.
    let has_source = has_mode || number == GPU_FREQUENCY_CLOCK;
    if number != GPU_FREQUENCY_OFF && has_source {
        if event == 2 {
            return Err(SECOND_EVENT.into());
        }
        if !has_mode {
            return Err(NO_FIELD.into());
        }
    }
    if event == 1 && has_mode {
        return change_source(frequency, number, request.tick, state);
    }
    Ok(vec![GpuChange::DisplayFrequencySet(frequency)])
}

/// The changes of a call at `tick` that sets the frequency `number` for the
/// display event of the driven output, which `frequency` already holds.
fn change_source(
    mut frequency: GpuDisplayFrequency,
    number: u32,
    tick: GuestTicks,
    state: &GpuState,
) -> Result<Vec<GpuChange>, OperationError> {
    let clock_or_off = matches!(number, GPU_FREQUENCY_CLOCK | GPU_FREQUENCY_OFF);
    let source_stays = frequency.video_mode_runs() && !clock_or_off;
    let next = state.next_display_event();
    if !source_stays && next.is_some_and(|next| next <= tick) {
        return Err(EVENT_DUE.into());
    }
    match number {
        GPU_FREQUENCY_CLOCK => {
            frequency.source = GpuEventSource::Clock(tick.checked_add(PERIOD));
            frequency.on = true;
        }
        GPU_FREQUENCY_OFF => {
            if let GpuEventSource::Clock(next) = &mut frequency.source {
                *next = None;
            }
            frequency.on = false;
        }
        _ => return Ok(video_mode_on(frequency, tick, state)),
    }
    // After the events stop, no time can show the next blank.
    frequency.blank_missed |= !state.events_have_work(None);
    Ok(vec![GpuChange::DisplayFrequencySet(frequency)])
}

/// The changes of a call at `tick` that sets the flip mode of each head in
/// `modes`, a list of heads with their modes.
///
/// lv1 also turns the display events of the head's output on.
///
/// # Errors
///
/// The function fails in these cases:
/// - a display event is due by `tick`; see [`no_display_event_is_due`];
/// - a head in `modes` shows the driven output, and a call turned the clock of
///   that output off.
///
/// Facts: `lv1.gpu.display_frequency.flip_mode`.
pub(super) fn flip_modes(
    modes: &[(usize, u32)],
    tick: GuestTicks,
    state: &GpuState,
) -> Result<Vec<GpuChange>, UnmodelledError> {
    no_display_event_is_due(state, tick, EVENT_DUE_BEFORE_MODE)?;
    let set = |&(head, mode)| GpuChange::FlipModeSet { head, mode };
    let mut changes: Vec<GpuChange> = modes.iter().map(set).collect();
    let outputs = state.display().map(|display| display.outputs);
    let shows = |&(head, _): &(usize, u32)| {
        outputs.is_some_and(|outputs| outputs.get(head) == Some(&GPU_DRIVEN_OUTPUT))
    };
    let frequency = state.display_frequency();
    if !frequency.on && modes.iter().any(shows) {
        if let GpuEventSource::Clock(_) = frequency.source {
            return Err(STOPPED_CLOCK);
        }
        changes.extend(video_mode_on(frequency, tick, state));
    }
    Ok(changes)
}

/// The changes of a call at `tick` that couples the flips of the two display
/// heads, or uncouples them. An uncoupling also sets the stored flip mode of
/// each head again [OFW-4.93 lv1 a:0x223750-0x2237B0].
///
/// A coupling adds only register writes to a later flip
/// [OFW-4.93 lv1 a:0x224B80-0x224BA4].
///
/// # Errors
///
/// An uncoupling fails when [`flip_modes`] does.
pub(super) fn couple(
    coupled: bool,
    tick: GuestTicks,
    state: &GpuState,
) -> Result<Vec<GpuChange>, UnmodelledError> {
    let (Some(device), Some(display)) = (state.device(), state.display()) else {
        return Ok(Vec::new());
    };
    let mut changes = vec![GpuChange::DisplaySet(GpuDisplay {
        coupled,
        ..display.clone()
    })];
    if !coupled {
        let modes = [0, 1].map(|head| (head, device.heads[head].flip_mode));
        changes.extend(flip_modes(&modes, tick, state)?);
    }
    Ok(changes)
}

/// The change of the frequencies that a new context makes at `tick` after the
/// events stopped. The value is `None` in these cases:
/// - the partition holds a context, or a flip waits for an event;
/// - the video mode gives the events.
///
/// The change moves the clock past `tick`. The clock of lv1 runs with no
/// context, but the model gives no event after the events stopped. The model
/// also keeps no time of a vertical blank then, so it takes a blank as
/// missed.
pub(super) fn at_first_context(state: &GpuState, tick: GuestTicks) -> Option<GpuChange> {
    let mut frequency = state.display_frequency();
    if state.events_have_work(None) || frequency.video_mode_runs() {
        return None;
    }
    if let GpuEventSource::Clock(next) = &mut frequency.source {
        *next = next.and_then(|next| first_after(next, tick));
    }
    frequency.blank_missed = true;
    Some(GpuChange::DisplayFrequencySet(frequency))
}

#[cfg(test)]
#[path = "tests/display_frequency_tests.rs"]
mod tests;
