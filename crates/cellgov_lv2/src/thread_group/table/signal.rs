//! Stores each SPU thread's `SPU_Cfg` signal configuration and saved signal values.

use super::ThreadGroupTable;
use crate::thread_group::GroupState;
use cellgov_event::UnitId;

impl ThreadGroupTable {
    /// Read the signal configuration of an initialized thread.
    /// The method returns the live value when the group is running and the slot has one.
    /// The method returns the saved value in all other cases.
    pub fn signal_config(&self, thread_id: u32) -> Option<u64> {
        let (group_id, slot) = self.slot_of_thread(thread_id)?;
        let group = self.groups.get(group_id)?;
        let s = group.slots.get(&slot)?;
        Some(match group.state {
            GroupState::Running => s.live_signal_config.unwrap_or(s.signal_config),
            _ => s.signal_config,
        })
    }

    /// Set the signal configuration of an initialized thread.
    /// If the group is running, the method updates the live value. Otherwise, it updates the saved value.
    /// An unknown thread ID returns `false`.
    pub fn set_signal_config(&mut self, thread_id: u32, value: u64) -> bool {
        let Some((group_id, slot)) = self.slot_of_thread(thread_id) else {
            return false;
        };
        let Some(mut group) = self.groups.get_mut(group_id) else {
            return false;
        };
        let running = group.state == GroupState::Running;
        match group.slots.get_mut(&slot) {
            Some(s) if running => {
                s.live_signal_config = Some(value);
                true
            }
            Some(s) => {
                s.signal_config = value;
                true
            }
            None => false,
        }
    }

    /// Saves a signal value in the mode that the saved configuration selects for this register.
    ///
    /// Call this method only when the thread has no live unit.
    /// The method returns `false` in these cases:
    ///
    /// - No initialized thread has `thread_id`.
    /// - `register` is outside `0..=1`.
    pub fn save_signal(&mut self, thread_id: u32, register: u8, value: u32) -> bool {
        let Some((group_id, slot)) = self.slot_of_thread(thread_id) else {
            return false;
        };
        let Some(mut group) = self.groups.get_mut(group_id) else {
            return false;
        };
        let Some(s) = group.slots.get_mut(&slot) else {
            return false;
        };
        let index = usize::from(register);
        let Some(kept) = s.saved_signals.get_mut(index) else {
            return false;
        };
        let or_mode = s.signal_config >> index & 1 == 1;
        *kept = Some(match *kept {
            Some(old) if or_mode => old | value,
            _ => value,
        });
        true
    }

    /// Read the signal configuration of a registered SPU unit, including a finished unit.
    /// This scans the thread-to-unit table.
    pub fn signal_config_of_unit(&self, unit_id: UnitId) -> Option<u64> {
        let thread_id = self
            .thread_id_to_unit
            .iter()
            .find(|(_, &raw)| raw == unit_id.raw())
            .map(|(tid, _)| tid)?;
        self.signal_config(thread_id)
    }

    /// Read the saved signals for a registered SPU unit, with register 1 at index zero.
    /// This scans the thread-to-unit table. A group start uses each value that is present.
    pub fn saved_signals_of_unit(&self, unit_id: UnitId) -> [Option<u32>; 2] {
        let Some(thread_id) = self
            .thread_id_to_unit
            .iter()
            .find(|(_, &raw)| raw == unit_id.raw())
            .map(|(tid, _)| tid)
        else {
            return [None; 2];
        };
        self.slot_of_thread(thread_id)
            .and_then(|(group_id, slot)| {
                self.groups
                    .get(group_id)?
                    .slots
                    .get(&slot)
                    .map(|s| s.saved_signals)
            })
            .unwrap_or([None; 2])
    }
}
