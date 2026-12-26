//! Per-unit pending message / syscall-return / register-write / CR-field
//! buffers, and the resume mark.
//!
//! Producers (the commit pipeline and HLE dispatch) deposit values here
//! addressed by `UnitId`; the runtime drains the relevant entries into
//! the unit's `ExecutionContext` at the start of its next step.

use cellgov_event::UnitId;
use cellgov_exec::{CompareFields, CompareResult, ResumeKind};

use super::UnitRegistry;

impl UnitRegistry {
    /// Push a received mailbox message into the unit's inbox.
    ///
    /// Silently drops writes to unknown ids (debug-assert first) to
    /// keep the pending map registry-consistent.
    pub fn push_receive(&mut self, id: UnitId, message: u32) {
        if !self.units.contains_key(&id) {
            debug_assert!(
                false,
                "push_receive for unknown UnitId {id:?} (would leak into pending_receives)"
            );
            return;
        }
        self.pending_receives.entry(id).or_default().push(message);
    }

    /// Drains all pending receives for `id` in push order.
    #[inline]
    pub fn drain_receives(&mut self, id: UnitId) -> Vec<u32> {
        if self.pending_receives.is_empty() {
            return Vec::new();
        }
        self.pending_receives.remove(&id).unwrap_or_default()
    }

    /// Store a syscall return code for `id`. Unknown-id policy matches
    /// [`Self::push_receive`].
    pub fn set_syscall_return(&mut self, id: UnitId, code: u64) {
        if !self.units.contains_key(&id) {
            debug_assert!(
                false,
                "set_syscall_return for unknown UnitId {id:?} \
                 (would leak into pending_syscall_returns)"
            );
            return;
        }
        self.pending_syscall_returns.insert(id, code);
    }

    /// Whether `id` holds a syscall return that its next step takes.
    pub fn has_syscall_return(&self, id: UnitId) -> bool {
        self.pending_syscall_returns.contains_key(&id)
    }

    /// Drains the pending syscall return for `id`, if present.
    #[inline]
    pub fn drain_syscall_return(&mut self, id: UnitId) -> Option<u64> {
        if self.pending_syscall_returns.is_empty() {
            return None;
        }
        self.pending_syscall_returns.remove(&id)
    }

    /// Take `id`'s resume mark: its [`ResumeKind`], or `None` when no
    /// clock sync found it resumed since its last step.
    #[inline]
    pub fn take_resumed(&mut self, id: UnitId) -> Option<ResumeKind> {
        self.resumed.remove(&id)
    }

    /// Queue a register write for the next step of `id`. Unknown-id
    /// policy matches [`Self::push_receive`].
    pub fn push_register_write(&mut self, id: UnitId, reg: u8, value: u64) {
        if !self.units.contains_key(&id) {
            debug_assert!(
                false,
                "push_register_write for unknown UnitId {id:?} \
                 (would leak into pending_register_writes)"
            );
            return;
        }
        self.pending_register_writes
            .entry(id)
            .or_default()
            .push((reg, value));
    }

    /// Queue CR fields for the next step of `id`, in place of any queued
    /// ones. Unknown-id policy matches [`Self::push_receive`].
    pub fn set_compare_fields(&mut self, id: UnitId, fields: CompareFields) {
        if !self.units.contains_key(&id) {
            debug_assert!(
                false,
                "set_compare_fields for unknown UnitId {id:?} \
                 (would leak into pending_compare_fields)"
            );
            return;
        }
        self.pending_compare_fields.insert(id, fields);
    }

    /// Queue CR0 for the next step of `id`, and keep the other queued CR
    /// fields. Unknown-id policy matches [`Self::push_receive`].
    pub fn set_compare_cr0(&mut self, id: UnitId, result: CompareResult) {
        if !self.units.contains_key(&id) {
            debug_assert!(
                false,
                "set_compare_cr0 for unknown UnitId {id:?} \
                 (would leak into pending_compare_fields)"
            );
            return;
        }
        self.pending_compare_fields.entry(id).or_default().0[0] = Some(result);
    }

    /// Drains the pending CR fields for `id`, if present.
    #[inline]
    pub fn drain_compare_fields(&mut self, id: UnitId) -> Option<CompareFields> {
        if self.pending_compare_fields.is_empty() {
            return None;
        }
        self.pending_compare_fields.remove(&id)
    }

    /// Drains pending register writes for `id` in push order.
    #[inline]
    pub fn drain_register_writes(&mut self, id: UnitId) -> Vec<(u8, u64)> {
        if self.pending_register_writes.is_empty() {
            return Vec::new();
        }
        self.pending_register_writes.remove(&id).unwrap_or_default()
    }
}

#[cfg(test)]
#[path = "tests/resumed_tests.rs"]
mod resumed_tests;
