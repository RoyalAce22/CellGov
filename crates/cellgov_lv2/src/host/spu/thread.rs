//! SPU thread setup: `sys_spu_thread_initialize`.

use cellgov_diag::{Gap, System};
use cellgov_effects::{Effect, WritePayload};
use cellgov_event::UnitId;
use cellgov_mem::ByteRange;
use cellgov_ps3_abi::lv2::errno;
use cellgov_ps3_abi::lv2::spu;
use cellgov_time::GuestTicks;

use super::image::{UserImageRefusal, SEGMENT_END};
use crate::dispatch::Lv2Dispatch;
use crate::host::guest_struct::{read_be_u32, GuestStruct};
use crate::host::{Lv2Host, Lv2Runtime};
use crate::request::Lv2Request;
use crate::thread_group::MAX_SLOTS_PER_GROUP;

impl Lv2Host {
    /// Binds an image and its arguments to a group slot and writes the thread id.
    ///
    /// A kernel image record carries its image id in `entry_point`. A user image
    /// record carries a table with 24 bytes per segment. The table requires:
    ///
    /// - An entry address inside local store.
    /// - One to 32 segments.
    /// - At least one COPY segment. Every COPY source has 4-byte alignment.
    /// - At most one INFO segment, up to 256 bytes.
    /// - Loadable segments that are 16-byte aligned, fit in local store, and do not overlap.
    ///
    /// Group start has no guest-memory access. This call copies the user image
    /// and arguments, and group destroy removes the user image. A free slot may
    /// lie beyond the declared thread count.
    ///
    /// # Errors
    ///
    /// - `CELL_EINVAL` if `thread_num` is outside the map. This check precedes all
    ///   pointer reads, as in `spu_group_init_limits`.
    /// - `CELL_EINVAL` for an unknown record type, a user image outside the bounds
    ///   above, or a thread id overflow.
    /// - `CELL_EFAULT` if an input record or its data is unreadable.
    /// - `CELL_ESRCH` for an unknown group or missing kernel image.
    /// - `CELL_EBUSY` under any of these conditions:
    ///   - The slot already holds a thread.
    ///   - The group is past its initial state.
    ///   - The group has no free thread capacity.
    pub(in crate::host) fn dispatch_thread_initialize(
        &mut self,
        req: Lv2Request,
        requester: UnitId,
        rt: &dyn Lv2Runtime,
        tick: GuestTicks,
    ) -> Lv2Dispatch {
        self.obs.spu_thread_initialize_dispatches =
            self.obs.spu_thread_initialize_dispatches.wrapping_add(1);
        let (thread_ptr, group_id, thread_num, img_ptr, attr_ptr, arg_ptr) = match req {
            Lv2Request::SpuThreadInitialize {
                thread_ptr,
                group_id,
                thread_num,
                img_ptr,
                attr_ptr,
                arg_ptr,
            } => (thread_ptr, group_id, thread_num, img_ptr, attr_ptr, arg_ptr),
            other => {
                debug_assert!(
                    false,
                    "dispatch_thread_initialize got wrong request variant: {other:?}"
                );
                return Lv2Dispatch::immediate(errno::CELL_EINVAL.into());
            }
        };

        if thread_num >= MAX_SLOTS_PER_GROUP {
            return Lv2Dispatch::immediate(errno::CELL_EINVAL.into());
        }

        let image_word = |offset: u32| read_be_u32(rt, u64::from(img_ptr) + u64::from(offset));
        let Some(image_type) = image_word(spu::image::TYPE_OFFSET) else {
            return Lv2Dispatch::immediate(errno::CELL_EFAULT.into());
        };
        let (kernel_handle, user_image) = match image_type {
            spu::image::TYPE_KERNEL => {
                let Some(handle) = image_word(spu::image::ENTRY_OFFSET) else {
                    return Lv2Dispatch::immediate(errno::CELL_EFAULT.into());
                };
                (handle, None)
            }
            spu::image::TYPE_USER => match self.parse_user_image(img_ptr, rt) {
                Ok(parsed) => (0, Some(parsed)),
                Err(UserImageRefusal::Unreadable) => {
                    return Lv2Dispatch::immediate(errno::CELL_EFAULT.into());
                }
                Err(UserImageRefusal::Invalid(site)) => {
                    self.note_refused_user_image(site, img_ptr);
                    return Lv2Dispatch::immediate(errno::CELL_EINVAL.into());
                }
            },
            _ => return Lv2Dispatch::immediate(errno::CELL_EINVAL.into()),
        };

        // The caller can reuse its argument block immediately after initialization.
        // If `arg_ptr` is null, all four arguments are zero.
        let args = if arg_ptr == 0 {
            [0u64; 4]
        } else {
            match GuestStruct::read(rt, arg_ptr as u64, 32) {
                Some(block) => std::array::from_fn(|i| block.u64_at(i * 8)),
                None => {
                    return Lv2Dispatch::immediate(errno::CELL_EFAULT.into());
                }
            }
        };

        let thread_id = match group_id
            .checked_mul(MAX_SLOTS_PER_GROUP)
            .and_then(|base| base.checked_add(thread_num))
        {
            Some(id) => id,
            None => {
                return Lv2Dispatch::immediate(errno::CELL_EINVAL.into());
            }
        };

        let (handle, registered_user) = match user_image {
            Some((entry, segments)) => {
                let handle = self
                    .content_store_mut()
                    .register_user_image(entry, segments);
                (handle, Some(handle))
            }
            None => {
                // Keep closed IDs in the kernel table to prevent a content-store lookup.
                let kernel_handle = match self.state.spu_image_ids.get(kernel_handle).copied() {
                    Some(0) => return Lv2Dispatch::immediate(errno::CELL_ESRCH.into()),
                    Some(handle) => handle,
                    None => kernel_handle,
                };
                // `SpuImageHandle::new` refuses the reserved handle 0.
                let Some(handle) = crate::image::SpuImageHandle::new(kernel_handle) else {
                    return Lv2Dispatch::immediate(errno::CELL_ESRCH.into());
                };
                if self.state.content.lookup_by_handle(handle).is_none() {
                    return Lv2Dispatch::immediate(errno::CELL_ESRCH.into());
                }
                (handle, None)
            }
        };
        let refusal = match self
            .state
            .groups
            .initialize_thread(group_id, thread_num, handle, args)
        {
            Ok(()) => None,
            Err(crate::thread_group::InitializeThreadError::UnknownGroup) => {
                Some(errno::CELL_ESRCH)
            }
            Err(crate::thread_group::InitializeThreadError::SlotAlreadyInitialized) => {
                Some(errno::CELL_EBUSY)
            }
            Err(crate::thread_group::InitializeThreadError::GroupAlreadyStarted { .. }) => {
                Some(errno::CELL_EBUSY)
            }
            Err(crate::thread_group::InitializeThreadError::GroupFull { .. }) => {
                Some(errno::CELL_EBUSY)
            }
            Err(crate::thread_group::InitializeThreadError::SlotOutOfRange) => {
                Some(errno::CELL_EINVAL)
            }
        };
        if let Some(code) = refusal {
            if let Some(user) = registered_user {
                self.content_store_mut().withdraw_user_image(user);
            }
            return Lv2Dispatch::immediate(code.into());
        }
        // CellGov does not read the attribute for another purpose, so a null or an unreadable
        // one is no refusal.
        let options =
            rt.peek_be_u32(u64::from(attr_ptr) + u64::from(spu::thread_attr::OPTION_OFFSET));
        if attr_ptr != 0 && options.is_some_and(|options| options != 0) {
            self.assume(Gap::not_modelled(
                System::Lv2,
                "the options of an SPU thread",
            ));
        }

        let range = ByteRange::contiguous_u32(thread_ptr, 4);
        let effect = Effect::shared_write(
            range,
            WritePayload::from_slice(&thread_id.to_be_bytes()),
            requester,
            tick,
        );

        Lv2Dispatch::Immediate {
            code: 0,
            effects: vec![effect],
        }
    }

    /// Records the refusal at `site` of the user image record at `img_ptr`.
    fn note_refused_user_image(&mut self, site: &'static str, img_ptr: u32) {
        self.log_invariant_break(
            site,
            format_args!(
                "sys_spu_thread_initialize refused the user image record at 0x{img_ptr:08x}"
            ),
        );
        if site == SEGMENT_END {
            self.assume(Gap::not_modelled(
                System::Lv2,
                "an SPU segment that ends past the local store",
            ));
        }
    }
}
