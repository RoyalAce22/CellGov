//! The `_sys_prx_*` start, stop and unload arms.

use cellgov_diag::{Gap, System};
use cellgov_event::UnitId;
use cellgov_ps3_abi::lv2::errno;
use cellgov_time::GuestTicks;

use crate::dispatch::Lv2Dispatch;
use cellgov_ps3_abi::lv2::prx::return_code;

use crate::host::guest_struct::read_be_u64;
use crate::host::{Lv2Host, Lv2Runtime};

/// The gap behind the `NO_ENTRY` of a start.
const START_ENTRY: Gap = Gap::not_modelled(
    System::Lv2,
    "the start entry that the kernel gives for a module",
);
/// The gap behind the `NO_ENTRY` of a stop.
const STOP_ENTRY: Gap = Gap::not_modelled(
    System::Lv2,
    "the stop entry that the kernel gives for a module",
);
/// The gap of a stop report whose change of the module state CellGov drops.
///
/// [OFW-4.93 lv2_kernel a:0x8000000000088E08-0x8000000000088E60] A report of 0 stops the module from any state, unless the kernel fails to remove its libraries. That failure and each other report make it a started module.
const STOP_REPORT: Gap = Gap::not_modelled(System::Lv2, "this report of a module stop");

impl Lv2Host {
    /// `_sys_prx_start_module` (481): the two-phase start handshake.
    ///
    /// `pOpt->cmd & 0xF` selects the phase:
    ///
    /// 1. Phase 1 moves an `Initialized` module to `Starting` and writes `NO_ENTRY`.
    ///    CellGov runs the firmware module's `module_start` at boot.
    ///    A module in any other state, `Starting` included, returns `CELL_PRX_ERROR_ERROR`.
    /// 2. Phase 2 reports a module start result. A report of
    ///    `SYS_PRX_RESIDENT` marks the module started, and a later
    ///    unload then answers `NOT_REMOVABLE`. Any other report
    ///    withdraws the module.
    ///
    /// The option includes `entry2` unless `size` equals `MIN_SIZE`.
    /// The liblv2.sprx wrapper uses the extended form.
    ///
    /// # Errors
    ///
    /// - `CELL_EINVAL` for null `id`, an `id` with bit 31 set, or null
    ///   `pOpt`. The `lv2_prx_start_gate` capture answers EINVAL for
    ///   such an id with a readable option, before the lookup.
    /// - `CELL_ESRCH` when `id` names no loaded module.
    /// - `CELL_PRX_ERROR_ERROR` for a command nibble that is neither
    ///   1 nor 2, or a phase 1 to a module not just loaded.
    /// - `CELL_EFAULT` when `pOpt` is unreadable or the struct would
    ///   not fit inside the 32-bit guest address space.
    /// - `CELL_EINVAL` when `id` or `pOpt` carries high bits, per
    ///   [`Lv2Host::narrow_u32_args`].
    /// - The low word of `pOpt->res` when a phase-2 report carries a
    ///   value other than `SYS_PRX_RESIDENT`. A zero low word answers `CELL_OK`.
    ///   See the console captures `lv2_prx_states_more` and `lv2_prx_states_last`.
    ///
    /// Facts: `lv2.prx.start_command_nibble`.
    pub(in crate::host::dispatch_route) fn dispatch_prx_start_module(
        &mut self,
        args: [u64; 8],
        requester: UnitId,
        rt: &dyn Lv2Runtime,
        tick: GuestTicks,
    ) -> Lv2Dispatch {
        use cellgov_ps3_abi::lv2::prx::{
            start_cmd, start_stop_option as opt, CELL_PRX_ERROR_ERROR, PRX_ID_SIGN_BIT,
            SYS_PRX_RESIDENT,
        };
        use cellgov_ps3_abi::lv2::syscall;

        let Some([id, p_opt]) = self.narrow_u32_args(
            syscall::SYS_PRX_START_MODULE,
            [("id", args[0]), ("pOpt", args[2])],
        ) else {
            return Lv2Dispatch::immediate(errno::CELL_EINVAL.into());
        };
        if id == 0 || id & PRX_ID_SIGN_BIT != 0 || p_opt == 0 {
            return Lv2Dispatch::immediate(errno::CELL_EINVAL.into());
        }
        if self.state.prx_registry.lookup_by_id(id).is_none() {
            return Lv2Dispatch::immediate(errno::CELL_ESRCH.into());
        }
        if p_opt.checked_add(opt::MIN_SIZE as u32).is_none() {
            self.log_invariant_break(
                "dispatch.prx_start_module_p_opt_wraps",
                format_args!(
                    "_sys_prx_start_module option struct at p_opt={p_opt:#010x} wraps u32; \
                     returning CELL_EFAULT (struct does not fit in 32-bit guest address space)"
                ),
            );
            return Lv2Dispatch::immediate(errno::CELL_EFAULT.into());
        }

        let Some(size) = read_be_u64(rt, u64::from(p_opt + opt::SIZE_OFFSET)) else {
            self.log_invariant_break(
                "dispatch.prx_start_module_size_unreadable",
                format_args!(
                    "_sys_prx_start_module pOpt={p_opt:#010x} size field unreadable; \
                     returning CELL_EFAULT"
                ),
            );
            return Lv2Dispatch::immediate(errno::CELL_EFAULT.into());
        };
        if size != opt::MIN_SIZE && p_opt.checked_add(opt::ENTRY2_OFFSET + 8).is_none() {
            self.log_invariant_break(
                "dispatch.prx_start_module_entry2_wraps",
                format_args!(
                    "_sys_prx_start_module extended option struct at p_opt={p_opt:#010x} \
                     (size={size:#x}) wraps u32 at entry2; returning CELL_EFAULT"
                ),
            );
            return Lv2Dispatch::immediate(errno::CELL_EFAULT.into());
        }
        let Some(cmd) = read_be_u64(rt, u64::from(p_opt + opt::CMD_OFFSET)) else {
            self.log_invariant_break(
                "dispatch.prx_start_module_cmd_unreadable",
                format_args!(
                    "_sys_prx_start_module pOpt={p_opt:#010x} cmd field unreadable; \
                     returning CELL_EFAULT"
                ),
            );
            return Lv2Dispatch::immediate(errno::CELL_EFAULT.into());
        };

        match cmd & start_cmd::MASK {
            start_cmd::GET_ENTRY => {
                // Only a module just loaded starts: the console refuses a
                // second start of a started module and a start of a
                // stopped one (`lv2_prx_states`, `lv2_prx_states_more`).
                // [OFW-4.93 lv2_kernel a:0x8000000000087AA0-0x8000000000087AC8] The start gives this error for each module state but the loaded one.
                if self.state.prx_registry.begin_start(id)
                    != Some(crate::prx_registry::PrxState::Initialized)
                {
                    return Lv2Dispatch::immediate(return_code(CELL_PRX_ERROR_ERROR));
                }
                self.assume(START_ENTRY);
                let mut effects = vec![self.write_be_u64(
                    requester,
                    p_opt + opt::ENTRY_OFFSET,
                    opt::NO_ENTRY,
                    tick,
                )];
                if size != opt::MIN_SIZE {
                    effects.push(self.write_be_u64(
                        requester,
                        p_opt + opt::ENTRY2_OFFSET,
                        opt::NO_ENTRY,
                        tick,
                    ));
                }
                Lv2Dispatch::Immediate { code: 0, effects }
            }
            start_cmd::REPORT_RESULT => {
                let Some(res) = read_be_u64(rt, u64::from(p_opt + opt::RES_OFFSET)) else {
                    self.log_invariant_break(
                        "dispatch.prx_start_module_res_unreadable",
                        format_args!(
                            "_sys_prx_start_module pOpt={p_opt:#010x} res field unreadable; \
                             returning CELL_EFAULT"
                        ),
                    );
                    return Lv2Dispatch::immediate(errno::CELL_EFAULT.into());
                };
                if res == SYS_PRX_RESIDENT {
                    self.state.prx_registry.mark_started(id);
                    return Lv2Dispatch::immediate(0);
                }
                // The liblv2.sprx wrapper reports zero after `NO_ENTRY`.
                self.log_invariant_break(
                    "dispatch.prx_start_module_unexpected_res",
                    format_args!(
                        "_sys_prx_start_module id={id:#010x} cmd=2 reported res={res:#018x} \
                         after phase 1 returned NO_ENTRY; withdrawing the module and returning \
                         res & 0xFFFF_FFFF (CELL_OK when the low word is zero)"
                    ),
                );
                self.state.prx_registry.withdraw(id);
                Lv2Dispatch::immediate(res & 0xFFFF_FFFF)
            }
            other => {
                self.log_invariant_break(
                    "dispatch.prx_start_module_unknown_cmd",
                    format_args!(
                        "_sys_prx_start_module id={id:#010x} cmd nibble {other:#x} is not \
                         GET_ENTRY(1) or REPORT_RESULT(2); returning CELL_PRX_ERROR_ERROR"
                    ),
                );
                Lv2Dispatch::immediate(return_code(CELL_PRX_ERROR_ERROR))
            }
        }
    }

    /// `_sys_prx_stop_module` (482): the two-phase stop handshake.
    ///
    /// `pOpt->cmd & 0xF` selects the arm, as sc 481 does:
    ///
    /// 1. Phase 1 moves a `Started` module to `Stopping` and hands
    ///    the caller the entry to invoke. CellGov never runs guest
    ///    `module_stop`, so this phase reports `NO_ENTRY`. liblv2
    ///    then skips the call and reports zero.
    /// 2. Phase 2 with `res == 0` completes `Stopping -> Stopped`, or
    ///    stops a module that never started, and a later unload
    ///    withdraws the module. `res == 1` is
    ///    `CELL_PRX_ERROR_CAN_NOT_STOP` and puts a stopping module
    ///    back to started; any other value answers CELL_OK with no
    ///    transition.
    ///
    /// Nibbles 4 and 8 are the pair the teardown helper runs: 4 hands
    /// back the entries, 8 reports what they returned. Neither moves
    /// the module's state.
    ///
    /// A null `pOpt` answers `CELL_EINVAL` before the id is looked up,
    /// as the `lv2_prx_gates` capture reads for an unknown id. Unlike
    /// sc 481, an id with bit 31 set is only looked up.
    ///
    /// # Errors
    ///
    /// - `CELL_EINVAL` for null `pOpt`.
    /// - `CELL_ESRCH` when `id` names no loaded module.
    /// - `CELL_PRX_ERROR_NOT_STARTED` / `ALREADY_STOPPED` /
    ///   `ALREADY_STOPPING` when cmd 1 / 4 / 8 finds the module in
    ///   the wrong state. Nibble 4 answers a stopped module
    ///   `ALREADY_STOPPING`.
    /// - `CELL_PRX_ERROR_CAN_NOT_STOP` when phase 2 reports `res == 1`.
    /// - `CELL_PRX_ERROR_ERROR` for a command nibble outside
    ///   1 / 2 / 4 / 8.
    /// - `CELL_EFAULT` when `pOpt` is unreadable or the struct would
    ///   not fit inside the 32-bit guest address space.
    /// - `CELL_EINVAL` when `id` or `pOpt` carries high bits, per
    ///   [`Lv2Host::narrow_u32_args`].
    pub(in crate::host::dispatch_route) fn dispatch_prx_stop_module(
        &mut self,
        args: [u64; 8],
        requester: UnitId,
        rt: &dyn Lv2Runtime,
        tick: GuestTicks,
    ) -> Lv2Dispatch {
        use crate::prx_registry::PrxState;
        use cellgov_ps3_abi::lv2::prx::{
            start_cmd, start_stop_option as opt, stop_cmd, CELL_PRX_ERROR_ALREADY_STOPPED,
            CELL_PRX_ERROR_ALREADY_STOPPING, CELL_PRX_ERROR_CAN_NOT_STOP, CELL_PRX_ERROR_ERROR,
            CELL_PRX_ERROR_NOT_STARTED,
        };
        use cellgov_ps3_abi::lv2::syscall;

        let Some([id, p_opt]) = self.narrow_u32_args(
            syscall::SYS_PRX_STOP_MODULE,
            [("id", args[0]), ("pOpt", args[2])],
        ) else {
            return Lv2Dispatch::immediate(errno::CELL_EINVAL.into());
        };
        if p_opt == 0 {
            return Lv2Dispatch::immediate(errno::CELL_EINVAL.into());
        }
        if self.state.prx_registry.lookup_by_id(id).is_none() {
            return Lv2Dispatch::immediate(errno::CELL_ESRCH.into());
        }
        if p_opt.checked_add(opt::MIN_SIZE as u32).is_none() {
            self.log_invariant_break(
                "dispatch.prx_stop_module_p_opt_wraps",
                format_args!(
                    "_sys_prx_stop_module option struct at p_opt={p_opt:#010x} wraps u32; \
                     returning CELL_EFAULT (struct does not fit in 32-bit guest address space)"
                ),
            );
            return Lv2Dispatch::immediate(errno::CELL_EFAULT.into());
        }

        let Some(size) = read_be_u64(rt, u64::from(p_opt + opt::SIZE_OFFSET)) else {
            self.log_invariant_break(
                "dispatch.prx_stop_module_size_unreadable",
                format_args!(
                    "_sys_prx_stop_module pOpt={p_opt:#010x} size field unreadable; \
                     returning CELL_EFAULT"
                ),
            );
            return Lv2Dispatch::immediate(errno::CELL_EFAULT.into());
        };
        if size != opt::MIN_SIZE && p_opt.checked_add(opt::ENTRY2_OFFSET + 8).is_none() {
            self.log_invariant_break(
                "dispatch.prx_stop_module_entry2_wraps",
                format_args!(
                    "_sys_prx_stop_module extended option struct at p_opt={p_opt:#010x} \
                     (size={size:#x}) wraps u32 at entry2; returning CELL_EFAULT"
                ),
            );
            return Lv2Dispatch::immediate(errno::CELL_EFAULT.into());
        }
        let Some(cmd) = read_be_u64(rt, u64::from(p_opt + opt::CMD_OFFSET)) else {
            self.log_invariant_break(
                "dispatch.prx_stop_module_cmd_unreadable",
                format_args!(
                    "_sys_prx_stop_module pOpt={p_opt:#010x} cmd field unreadable; \
                     returning CELL_EFAULT"
                ),
            );
            return Lv2Dispatch::immediate(errno::CELL_EFAULT.into());
        };

        let no_entry_effects = |host: &Self| {
            let mut effects =
                vec![host.write_be_u64(requester, p_opt + opt::ENTRY_OFFSET, opt::NO_ENTRY, tick)];
            if size != opt::MIN_SIZE {
                effects.push(host.write_be_u64(
                    requester,
                    p_opt + opt::ENTRY2_OFFSET,
                    opt::NO_ENTRY,
                    tick,
                ));
            }
            effects
        };
        // CellGov answers a stop of a `Starting` module as for one that never started.
        // `refuse_stop` marks that answer.
        let wrong_state = |state: PrxState| match state {
            PrxState::Initialized | PrxState::Starting => Some(CELL_PRX_ERROR_NOT_STARTED),
            PrxState::Stopped => Some(CELL_PRX_ERROR_ALREADY_STOPPED),
            PrxState::Stopping => Some(CELL_PRX_ERROR_ALREADY_STOPPING),
            PrxState::Started => None,
        };

        match cmd & start_cmd::MASK {
            start_cmd::GET_ENTRY => {
                let old = self
                    .state
                    .prx_registry
                    .begin_stop(id)
                    .expect("id lookup succeeded above");
                if let Some(err) = wrong_state(old) {
                    return self.refuse_stop(old, err);
                }
                self.assume(STOP_ENTRY);
                Lv2Dispatch::Immediate {
                    code: 0,
                    effects: no_entry_effects(self),
                }
            }
            start_cmd::REPORT_RESULT => {
                let Some(res) = read_be_u64(rt, u64::from(p_opt + opt::RES_OFFSET)) else {
                    self.log_invariant_break(
                        "dispatch.prx_stop_module_res_unreadable",
                        format_args!(
                            "_sys_prx_stop_module pOpt={p_opt:#010x} res field unreadable; \
                             returning CELL_EFAULT"
                        ),
                    );
                    return Lv2Dispatch::immediate(errno::CELL_EFAULT.into());
                };
                match res {
                    0 => {
                        // A report to a module that never started
                        // stops it: the console answers CELL_OK and
                        // then ALREADY_STOPPED (`lv2_prx_states_more`).
                        if !self.state.prx_registry.finish_stop(id)
                            && !self.state.prx_registry.stop_unstarted(id)
                        {
                            // The liblv2.sprx wrapper reports phase 2 after phase 1 succeeds.
                            // For this registry state, CellGov drops the kernel's transition.
                            self.log_invariant_break(
                                "dispatch.prx_stop_module_unexpected_state",
                                format_args!(
                                    "_sys_prx_stop_module id={id:#010x} cmd=2 res=0 but the \
                                     module is neither Stopping nor Initialized; returning \
                                     CELL_OK without a transition"
                                ),
                            );
                            self.assume(STOP_REPORT);
                        }
                        Lv2Dispatch::immediate(0)
                    }
                    1 => {
                        // A refusal restores the started state (`lv2_prx_states_more`).
                        self.log_invariant_break(
                            "dispatch.prx_stop_module_unexpected_res",
                            format_args!(
                                "_sys_prx_stop_module id={id:#010x} cmd=2 reported res=1 after \
                                 phase 1 returned NO_ENTRY; returning \
                                 CELL_PRX_ERROR_CAN_NOT_STOP"
                            ),
                        );
                        self.state.prx_registry.cancel_stop(id);
                        // The kernel makes the module a started one from each state.
                        let module = self.state.prx_registry.lookup_by_id(id);
                        if module.is_some_and(|module| module.state() != PrxState::Started) {
                            self.assume(STOP_REPORT);
                        }
                        Lv2Dispatch::immediate(return_code(CELL_PRX_ERROR_CAN_NOT_STOP))
                    }
                    other => {
                        // The low word of `res` holds the signed 32-bit module result.
                        // For a value other than 0 and 1, CellGov drops the kernel's transition.
                        self.log_invariant_break(
                            "dispatch.prx_stop_module_unexpected_res",
                            format_args!(
                                "_sys_prx_stop_module id={id:#010x} cmd=2 reported \
                                 res={other:#018x} after phase 1 returned NO_ENTRY; returning \
                                 CELL_OK with no state change"
                            ),
                        );
                        self.assume(STOP_REPORT);
                        Lv2Dispatch::immediate(0)
                    }
                }
            }
            stop_cmd::GET_ENTRIES => {
                let state = self
                    .state
                    .prx_registry
                    .lookup_by_id(id)
                    .expect("id lookup succeeded above")
                    .state();
                if state == PrxState::Stopped {
                    return Lv2Dispatch::immediate(return_code(CELL_PRX_ERROR_ALREADY_STOPPING));
                }
                if let Some(err) = wrong_state(state) {
                    return self.refuse_stop(state, err);
                }
                self.assume(STOP_ENTRY);
                Lv2Dispatch::Immediate {
                    code: 0,
                    effects: no_entry_effects(self),
                }
            }
            stop_cmd::REPORT_ENTRIES_RESULT => {
                let state = self
                    .state
                    .prx_registry
                    .lookup_by_id(id)
                    .expect("id lookup succeeded above")
                    .state();
                if state == PrxState::Stopped {
                    // [OFW-4.93 lv2_kernel a:0x8000000000088D84-0x8000000000088DF8] The kernel answers `CELL_PRX_ERROR_ALREADY_STOPPING` here.
                    self.assume(Gap::not_modelled(
                        System::Lv2,
                        "a teardown report for a stopped module",
                    ));
                }
                if let Some(err) = wrong_state(state) {
                    return self.refuse_stop(state, err);
                }
                // The console answers cmd 8 to a started module with
                // CELL_OK and writes neither entry (`lv2_prx_states`).
                self.log_invariant_break(
                    "dispatch.prx_stop_module_teardown_report_unmodelled",
                    format_args!(
                        "_sys_prx_stop_module id={id:#010x} cmd={cmd:#x} is the teardown \
                         handshake's report phase. Returning CELL_OK without reading res or \
                         completing Stopping -> Stopped"
                    ),
                );
                Lv2Dispatch::immediate(0)
            }
            other => {
                self.log_invariant_break(
                    "dispatch.prx_stop_module_unknown_cmd",
                    format_args!(
                        "_sys_prx_stop_module id={id:#010x} cmd nibble {other:#x} is not 1, 2, \
                         4, or 8; returning CELL_PRX_ERROR_ERROR"
                    ),
                );
                Lv2Dispatch::immediate(return_code(CELL_PRX_ERROR_ERROR))
            }
        }
    }

    /// The refusal `err` of a stop command for a module in `state`.
    ///
    /// [OFW-4.93 lv2_kernel a:0x8000000000088EC4-0x8000000000088F0C] The kernel refuses a stop of a module that is starting with `CELL_PRX_ERROR_ERROR`.
    /// CellGov gives another error, so that refusal is a stub.
    fn refuse_stop(&mut self, state: crate::prx_registry::PrxState, err: u32) -> Lv2Dispatch {
        if state == crate::prx_registry::PrxState::Starting {
            self.assume(Gap::not_modelled(
                System::Lv2,
                "the stop of a module that is starting",
            ));
        }
        Lv2Dispatch::immediate(return_code(err))
    }

    /// `_sys_prx_unload_module` (483): withdraw an `Initialized` or
    /// `Stopped` module with `CELL_OK`. For a `Started`, `Starting` or
    /// `Stopping` module the call answers `NOT_REMOVABLE` and still
    /// withdraws it, as the `lv2_prx_states_last` capture shows for a
    /// started module and for one between the two start phases. No
    /// capture unloads a `Stopping` module; CellGov withdraws it as it
    /// does a started one.
    ///
    /// # Errors
    ///
    /// - `CELL_ESRCH` when `id` names no loaded module, as the
    ///   `lv2_prx_states` capture answers an id already unloaded.
    /// - `CELL_PRX_ERROR_NOT_REMOVABLE` for a module in the `Started`,
    ///   `Starting` or `Stopping` state, which the call withdraws.
    /// - `CELL_EINVAL` when `id` carries high bits, per
    ///   [`Lv2Host::narrow_u32_args`].
    pub(in crate::host::dispatch_route) fn dispatch_prx_unload_module(
        &mut self,
        args: [u64; 8],
    ) -> Lv2Dispatch {
        use crate::prx_registry::PrxState;
        use cellgov_ps3_abi::lv2::prx::CELL_PRX_ERROR_NOT_REMOVABLE;
        use cellgov_ps3_abi::lv2::syscall;

        let Some([id]) = self.narrow_u32_args(syscall::SYS_PRX_UNLOAD_MODULE, [("id", args[0])])
        else {
            return Lv2Dispatch::immediate(errno::CELL_EINVAL.into());
        };
        match self.state.prx_registry.lookup_by_id(id) {
            None => Lv2Dispatch::immediate(errno::CELL_ESRCH.into()),
            Some(entry) => match entry.state() {
                PrxState::Initialized | PrxState::Stopped => {
                    let removed = self.state.prx_registry.withdraw_removable(id);
                    debug_assert!(removed.is_some(), "lookup said present and removable");
                    Lv2Dispatch::immediate(0)
                }
                state @ (PrxState::Started | PrxState::Starting | PrxState::Stopping) => {
                    if state == PrxState::Stopping {
                        self.assume(Gap::not_modelled(
                            System::Lv2,
                            "the unload of a module that is stopping",
                        ));
                    }
                    self.obs.prx_unload_rejections += 1;
                    self.state.prx_registry.withdraw(id);
                    Lv2Dispatch::immediate(return_code(CELL_PRX_ERROR_NOT_REMOVABLE))
                }
            },
        }
    }
}
