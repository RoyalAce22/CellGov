//! Builds syscall effects and decodes raw argument registers.

use cellgov_diag::{CallNumber, Gap, System};
use cellgov_effects::{Effect, WritePayload};
use cellgov_event::UnitId;
use cellgov_mem::ByteRange;
use cellgov_ps3_abi::lv2::{errno, syscall};

use crate::dispatch::Lv2Dispatch;

use crate::host::{Lv2Host, Lv2Runtime};
use cellgov_time::GuestTicks;

/// The gap of a call whose argument is outside the range of its field. CellGov
/// answers `CELL_EINVAL`.
pub(super) const WIDE_ARGUMENT: Gap =
    Gap::not_modelled(System::Lv2, "an argument outside the range of its field");

impl Lv2Host {
    /// Reads unsigned 32-bit fields from raw syscall arguments.
    ///
    /// Check width before testing any syscall-specific argument. Return
    /// `CELL_EINVAL` if this helper returns `None`, as
    /// [`crate::request::classify`] does for typed requests.
    ///
    /// The kernel result is unestablished for syscalls that use this helper.
    pub(in crate::host) fn narrow_u32_args<const N: usize>(
        &mut self,
        number: u64,
        fields: [(&'static str, u64); N],
    ) -> Option<[u32; N]> {
        let mut narrowed = [0u32; N];
        for (slot, (name, value)) in narrowed.iter_mut().zip(fields) {
            let Ok(v) = u32::try_from(value) else {
                self.log_call_break(
                    "dispatch.arg_high_bits",
                    CallNumber::System(number),
                    format_args!(
                        "u32 field {name}={value:#018x} carries high bits; \
                         returning CELL_EINVAL instead of answering about {low:#010x}",
                        low = value as u32
                    ),
                );
                self.assume(WIDE_ARGUMENT);
                return None;
            };
            *slot = v;
        }
        Some(narrowed)
    }

    /// Reads each signed 32-bit field from the low word of its register.
    ///
    /// The capture establishes this rule for `sys_ppu_thread_set_priority`.
    /// For every other caller, the low-word reading is CellGov's and is unestablished.
    ///
    /// Facts: `lv2.ppu_thread.priority_low_word`.
    pub(in crate::host::dispatch_route) fn low_i32_args<const N: usize>(
        fields: [u64; N],
    ) -> [i32; N] {
        fields.map(|value| value as i32)
    }

    /// Records TTY bytes and reports the requested byte count.
    ///
    /// CellGov uses one log for all descriptors. For an unreadable buffer,
    /// it records a diagnostic and still reports success with `len` bytes.
    /// The `lv2_timer_time_tty` capture shows the same answer for an unmapped buffer.
    ///
    /// # Errors
    ///
    /// - `CELL_EFAULT` for a null `nwritten_ptr`. The helper appends readable bytes before it checks this pointer.
    pub(super) fn dispatch_tty_write(
        &mut self,
        buf_ptr: u32,
        len: u32,
        nwritten_ptr: u32,
        requester: UnitId,
        rt: &dyn Lv2Runtime,
        tick: GuestTicks,
    ) -> Lv2Dispatch {
        if len > 0 {
            if let Some(bytes) = rt.read_committed(buf_ptr as u64, len as usize) {
                self.obs.tty_log.extend_from_slice(&bytes);
            } else {
                self.log_invariant_break(
                    "dispatch.tty_write_buffer_unmapped",
                    format_args!(
                        "sys_tty_write buf={buf_ptr:#010x} len={len} is unreadable; the \
                         bytes are discarded and CELL_OK still reports {len} written"
                    ),
                );
                const TEXT: Gap = Gap::not_modelled(System::Lv2, "the text of a TTY write")
                    .when("its buffer is not readable");
                self.assume(TEXT);
            }
        }
        self.immediate_write_u32(len, nwritten_ptr, requester, tick)
    }

    /// Loads a fresh PRX instance for `sys_prx_load_module` or `sys_prx_load_module_on_memcontainer`.
    ///
    /// Each instance starts in `Initialized`. Instances of a loaded firmware module
    /// share its boot-linked image. CellGov ignores the container argument to syscall 497.
    ///
    /// For a missing retail module under `/dev_flash/sys/external/`, CellGov
    /// registers a stub with its own module ID. A repeat load creates an
    /// instance of that stub. The stub models no kernel behavior, because a
    /// console's `dev_flash` always holds the module.
    ///
    /// Facts: `lv2.prx.load_fresh_id`.
    ///
    /// # Errors
    ///
    /// - `CELL_EFAULT` for an unreadable path or no NUL within 256 bytes.
    /// - `CELL_ENOMEM` if the registry has no ID for a fresh instance.
    ///   CellGov chose this answer. No capture exhausts the IDs.
    /// - `CELL_ENOENT` for a missing path or a path that is not UTF-8.
    ///   The UTF-8 rule is CellGov's. A module of the title gets the same
    ///   answer, because CellGov loads only the modules of the firmware.
    /// - `CELL_EINVAL` if `path_arg` has high bits.
    pub(super) fn resolve_prx_load(
        &mut self,
        number: u64,
        path_arg: u64,
        rt: &dyn Lv2Runtime,
    ) -> Lv2Dispatch {
        const PATH_CAP: usize = 256;
        const FIRMWARE_DIR: &str = "/dev_flash/sys/external/";
        const MODULE: Gap = Gap::not_provided(System::Lv2, "a module of the firmware");
        const CONTAINER: Gap =
            Gap::not_modelled(System::Lv2, "the memory container of a module load");
        const FILE: Gap = Gap::not_modelled(System::Lv2, "a module that the boot did not load");
        let Some([path_ptr]) = self.narrow_u32_args(number, [("path", path_arg)]) else {
            return Lv2Dispatch::immediate(errno::CELL_EINVAL.into());
        };
        let Some(bytes) = rt.read_committed_until(u64::from(path_ptr), PATH_CAP, 0) else {
            return Lv2Dispatch::immediate(errno::CELL_EFAULT.into());
        };
        debug_assert!(
            bytes.len() < PATH_CAP,
            "resolve_prx_load: read_committed_until returned a {PATH_CAP}-byte slice"
        );
        let Ok(path) = std::str::from_utf8(&bytes) else {
            self.obs.prx_load_not_found_count += 1;
            self.assume(FILE);
            return Lv2Dispatch::immediate(errno::CELL_ENOENT.into());
        };
        if let Some((of, base)) = self
            .state
            .prx_registry
            .lookup_by_path(path)
            .map(|entry| (entry.kernel_id(), entry.base()))
        {
            // Only the stub of a missing module has no image, so its base is 0.
            if base == 0 {
                self.assume(MODULE);
            }
            let Some(id) = self.state.prx_registry.register_instance(of) else {
                return Lv2Dispatch::immediate(errno::CELL_ENOMEM.into());
            };
            if number == syscall::SYS_PRX_LOAD_MODULE_ON_MEMCONTAINER {
                self.assume(CONTAINER);
            }
            return Lv2Dispatch::immediate(u64::from(id));
        }
        let stem = crate::prx_registry::extract_stem(path);
        if path.starts_with(FIRMWARE_DIR) && super::firmware_modules::is_known_firmware_stem(&stem)
        {
            self.obs.prx_load_hle_stub_count += 1;
            self.assume(MODULE);
            let name = stem.clone();
            let id = self
                .state
                .prx_registry
                .register(stem, name, 0, 0, 0, None, None);
            return Lv2Dispatch::immediate(u64::from(id));
        }
        // CellGov does not look for the file, so it can be there.
        if !stem.is_empty() && !path.starts_with(FIRMWARE_DIR) {
            self.assume(FILE);
        }
        self.obs.prx_load_not_found_count += 1;
        *self.obs.prx_load_misses.entry(path.to_owned()).or_insert(0) += 1;
        Lv2Dispatch::immediate(errno::CELL_ENOENT.into())
    }

    /// Stages a big-endian 32-bit write.
    ///
    /// # Errors
    ///
    /// Returns `CELL_EFAULT` if `ptr` is null.
    pub(in crate::host) fn immediate_write_u32(
        &self,
        value: u32,
        ptr: u32,
        source: UnitId,
        tick: GuestTicks,
    ) -> Lv2Dispatch {
        if ptr == 0 {
            return Lv2Dispatch::immediate(errno::CELL_EFAULT.into());
        }
        let write = Effect::shared_write(
            ByteRange::contiguous_u32(ptr, 4),
            WritePayload::from_slice(&value.to_be_bytes()),
            source,
            tick,
        );
        Lv2Dispatch::Immediate {
            code: 0,
            effects: vec![write],
        }
    }

    pub(in crate::host) fn efault_if_null(&self, ptrs: &[u32]) -> Option<Lv2Dispatch> {
        if ptrs.contains(&0) {
            Some(Lv2Dispatch::immediate(errno::CELL_EFAULT.into()))
        } else {
            None
        }
    }
}
