//! Routes syscall requests for [`Lv2Host`].

use cellgov_diag::{Gap, Outcome, System};
use cellgov_event::UnitId;
use cellgov_ps3_abi::lv2::{
    census::{lookup as lookup_census, PupCensusClass},
    errno, syscall,
};

use crate::dispatch::{Lv2Answer, Lv2Dispatch};
use crate::request::Lv2Request;

use crate::host::{Lv2Host, Lv2Runtime};

use super::helpers::WIDE_ARGUMENT;
use super::inline_arms::{import_gap, system_call_gap};

const TIMEZONE: Gap = Gap::not_modelled(System::Lv2, "the timezone setting");
const USER_MEMORY: Gap = Gap::not_modelled(
    System::Lv2,
    "the user memory that the image and the stacks take",
);
const TIMER: Gap = Gap::not_modelled(System::Lv2, "a timer object");
const RWLOCK: Gap = Gap::not_modelled(System::Lv2, "a read-write lock object");
const GUID: Gap = Gap::not_modelled(System::Lv2, "the GUID of a program");
const RSX_MEMORY_FREE: Gap = Gap::not_modelled(System::Lv2, "the release of RSX memory");
const RSX_CONTEXT_FREE: Gap = Gap::not_modelled(System::Lv2, "the release of an RSX context");
const YCON: Gap = Gap::not_modelled(System::Lv2, "the YCON interface");
const RSX_ATTRIBUTE: Gap = Gap::not_modelled(System::Lv2, "the RSX attributes");
const RESERVED_LEV: Gap = Gap::not_modelled(System::Lv2, "a system call with a reserved LEV");

impl Lv2Host {
    /// Dispatch one syscall request when the caller has no source ordinal and
    /// no use for the outcome. The returned [`Lv2Dispatch`] carries the effects
    /// for the caller to apply.
    pub fn dispatch(
        &mut self,
        request: Lv2Request,
        requester: UnitId,
        rt: &dyn Lv2Runtime,
    ) -> Lv2Dispatch {
        self.answer(request, requester, rt, None).dispatch
    }

    /// Dispatch a classified syscall, with its source ordinal for firmware
    /// census checks if the caller has one.
    ///
    /// The runtime supplies `ordinal` before request classification loses
    /// it.
    pub fn answer(
        &mut self,
        request: Lv2Request,
        requester: UnitId,
        rt: &dyn Lv2Runtime,
        ordinal: Option<u64>,
    ) -> Lv2Answer {
        let ordinal = ordinal.and_then(|ordinal| usize::try_from(ordinal).ok());
        let census_refuses = self.census_refuses(&request, ordinal);
        let arm: &'static str = crate::request::Lv2RequestKind::from(&request).into();
        let wait_timeout = request.wait_timeout_usec();
        self.obs.assumed = None;
        // Census refusals pass the same observation point as handler returns.
        let mut out = if census_refuses {
            let refusal = Lv2Dispatch::immediate(errno::CELL_ENOSYS.into());
            match request {
                // An import stub has a number past the table too. The guest called a
                // function through it, so CellGov lacks that import.
                Lv2Request::UnresolvedImport { nid } => {
                    Lv2Answer::missing(import_gap(nid), refusal)
                }
                // [OFW-4.93 lv2_kernel a:0x8000000000275BE0-0x8000000000275BE8] The kernel runs slot 0 for a number past its table, and slot 0 gives the same error.
                _ => Lv2Answer::handled(refusal),
            }
        } else {
            self.dispatch_routed(request, requester, rt)
        };
        if let (Outcome::Handled, Some(gap)) = (out.outcome, self.obs.assumed.take()) {
            out.outcome = Outcome::Stubbed(gap);
        }
        match &out.dispatch {
            Lv2Dispatch::Immediate { code, .. } | Lv2Dispatch::ImmediateRegisters { code, .. }
                if *code != 0 =>
            {
                *self.obs.dispatch_nonzero_returns.entry(*code).or_insert(0) += 1;
                *self
                    .obs
                    .dispatch_return_pairs
                    .entry((arm, *code))
                    .or_insert(0) += 1;
            }
            Lv2Dispatch::Block { .. } | Lv2Dispatch::BlockAndWake { .. } => {
                if let Some(timeout) = wait_timeout {
                    *self.obs.park_timeouts.entry((arm, timeout)).or_insert(0) += 1;
                }
            }
            _ => {}
        }
        out
    }

    /// Applies absence checks only to syscalls with a known ordinal and firmware.
    fn census_refuses(&self, request: &Lv2Request, ordinal: Option<usize>) -> bool {
        if matches!(request, Lv2Request::Hypercall { .. }) {
            return false;
        }
        let (Some(ordinal), Some(identity)) = (ordinal, self.firmware_identity()) else {
            return false;
        };
        matches!(
            lookup_census(&identity.pup_sha256_bytes, ordinal),
            PupCensusClass::Absent | PupCensusClass::OutOfRange
        )
    }

    /// The answer of the arm of `request`.
    ///
    /// Each arm states the outcome of its call:
    ///
    /// - `handled` for a call that CellGov models. It can omit kernel state
    ///   that the return value does not show.
    /// - [`Lv2Answer::stubbed`] and [`Lv2Answer::stubbed_ok`] for an assumed
    ///   result.
    /// - [`Lv2Answer::missing`] for a call that CellGov does not know.
    ///
    /// [`Lv2Host::assume`] makes a handled call a stub for one path.
    fn dispatch_routed(
        &mut self,
        request: Lv2Request,
        requester: UnitId,
        rt: &dyn Lv2Runtime,
    ) -> Lv2Answer {
        let tick = rt.current_tick();
        let handled = Lv2Answer::handled;
        match request {
            Lv2Request::SpuImageOpen { img_ptr, path_ptr } => {
                handled(self.dispatch_image_open(img_ptr, path_ptr, requester, rt, tick))
            }
            Lv2Request::SpuImageImport {
                handle_out,
                img_ptr,
                size,
                type_id,
            } => handled(
                self.dispatch_image_import(handle_out, img_ptr, size, type_id, requester, rt, tick),
            ),
            Lv2Request::SpuThreadGroupCreate {
                id_ptr,
                num_threads,
                priority,
                attr_ptr,
            } => handled(self.dispatch_group_create(
                crate::host::spu::GroupCreateArgs {
                    id_ptr,
                    num_threads,
                    priority,
                    attr_ptr,
                },
                requester,
                rt,
                tick,
            )),
            req @ Lv2Request::SpuThreadInitialize { .. } => {
                handled(self.dispatch_thread_initialize(req, requester, rt, tick))
            }
            Lv2Request::SpuThreadGroupStart { group_id } => {
                handled(self.dispatch_group_start(group_id))
            }
            Lv2Request::SpuThreadGroupDestroy { id } => handled(self.dispatch_group_destroy(id)),
            Lv2Request::SpuThreadGroupJoin {
                group_id,
                cause_ptr,
                status_ptr,
            } => {
                handled(self.dispatch_group_join(group_id, cause_ptr, status_ptr, requester, tick))
            }
            Lv2Request::SpuThreadGroupTerminate { group_id, value } => {
                handled(self.dispatch_group_terminate(group_id, value))
            }
            Lv2Request::SpuThreadGroupSuspend { group_id } => {
                handled(self.dispatch_group_suspend(group_id))
            }
            Lv2Request::SpuThreadGroupResume { group_id } => {
                handled(self.dispatch_group_resume(group_id))
            }
            Lv2Request::SpuThreadGroupYield { group_id } => {
                handled(self.dispatch_group_yield(group_id))
            }
            Lv2Request::SpuThreadGroupSetPriority { group_id, priority } => {
                handled(self.dispatch_group_set_priority(group_id, priority, requester))
            }
            Lv2Request::SpuThreadGroupGetPriority {
                group_id,
                priority_ptr,
            } => handled(self.dispatch_group_get_priority(group_id, priority_ptr, requester, tick)),
            Lv2Request::SpuThreadGetExitStatus {
                thread_id,
                status_ptr,
            } => handled(self.dispatch_get_exit_status(thread_id, status_ptr, requester, tick)),
            Lv2Request::SpuThreadSetArgument { thread_id, arg_ptr } => {
                handled(self.dispatch_set_argument(thread_id, arg_ptr, rt))
            }
            Lv2Request::SpuThreadWriteLs {
                thread_id,
                lsa,
                value,
                size,
            } => handled(self.dispatch_write_ls(thread_id, lsa, value, size, requester)),
            Lv2Request::SpuThreadReadLs {
                thread_id,
                lsa,
                value_ptr,
                size,
            } => handled(self.dispatch_read_ls(thread_id, lsa, value_ptr, size, requester, rt)),
            Lv2Request::SpuThreadWriteMb { thread_id, value } => {
                handled(self.dispatch_write_mb(thread_id, value, requester))
            }
            Lv2Request::SpuThreadWriteSnr {
                thread_id,
                number,
                value,
            } => handled(self.dispatch_write_snr(thread_id, number, value, requester)),
            Lv2Request::SpuThreadSetSpuCfg { thread_id, value } => {
                handled(self.dispatch_set_spu_cfg(thread_id, value))
            }
            Lv2Request::SpuThreadGetSpuCfg {
                thread_id,
                value_ptr,
            } => handled(self.dispatch_get_spu_cfg(thread_id, value_ptr, requester, tick)),
            Lv2Request::SpuThreadGroupConnectEvent {
                group_id,
                queue_id,
                event_type,
            } => handled(self.dispatch_group_connect_event(group_id, queue_id, event_type)),
            Lv2Request::SpuThreadGroupDisconnectEvent {
                group_id,
                event_type,
            } => handled(self.dispatch_group_disconnect_event(group_id, event_type)),
            Lv2Request::SpuThreadConnectEvent {
                thread_id,
                queue_id,
                event_type,
                port,
            } => handled(self.dispatch_thread_connect_event(thread_id, queue_id, event_type, port)),
            Lv2Request::SpuThreadDisconnectEvent {
                thread_id,
                event_type,
                port,
            } => handled(self.dispatch_thread_disconnect_event(thread_id, event_type, port)),
            Lv2Request::SpuThreadBindQueue {
                thread_id,
                queue_id,
                queue_number,
            } => handled(self.dispatch_thread_bind_queue(thread_id, queue_id, queue_number)),
            Lv2Request::SpuThreadUnbindQueue {
                thread_id,
                queue_number,
            } => handled(self.dispatch_thread_unbind_queue(thread_id, queue_number)),
            Lv2Request::SpuThreadGroupConnectEventAllThreads {
                group_id,
                queue_id,
                request_mask,
                port_ptr,
            } => handled(self.dispatch_group_connect_event_all_threads(
                group_id,
                queue_id,
                request_mask,
                port_ptr,
                requester,
                tick,
            )),
            Lv2Request::SpuThreadGroupDisconnectEventAllThreads { group_id, port } => {
                handled(self.dispatch_group_disconnect_event_all_threads(group_id, port))
            }
            Lv2Request::TtyWrite {
                buf_ptr,
                len,
                nwritten_ptr,
                ..
            } => handled(self.dispatch_tty_write(buf_ptr, len, nwritten_ptr, requester, rt, tick)),
            Lv2Request::LwMutexCreate { id_ptr, attr_ptr } => {
                handled(self.dispatch_lwmutex_create(id_ptr, attr_ptr, requester, tick))
            }
            Lv2Request::LwMutexDestroy { id } => handled(self.dispatch_lwmutex_destroy(id)),
            Lv2Request::LwMutexLock { id, mutex_ptr, .. } => {
                handled(self.dispatch_lwmutex_lock(id, mutex_ptr, requester))
            }
            Lv2Request::LwMutexUnlock { id } => {
                handled(self.dispatch_lwmutex_unlock(id, requester))
            }
            Lv2Request::LwMutexTryLock { id } => {
                handled(self.dispatch_lwmutex_trylock(id, requester))
            }
            Lv2Request::FsOpen {
                path_ptr,
                flags,
                fd_out_ptr,
                mode,
            } => handled(
                self.dispatch_fs_open(path_ptr, flags, fd_out_ptr, mode, requester, rt, tick),
            ),
            Lv2Request::FsClose { fd } => handled(self.dispatch_fs_close(fd)),
            Lv2Request::FsRead {
                fd,
                buf_ptr,
                nbytes,
                nread_out_ptr,
            } => handled(self.dispatch_fs_read(fd, buf_ptr, nbytes, nread_out_ptr, requester, rt)),
            Lv2Request::FsLseek {
                fd,
                offset,
                whence,
                pos_out_ptr,
            } => handled(self.dispatch_fs_lseek(fd, offset, whence, pos_out_ptr, requester, rt)),
            Lv2Request::FsFstat { fd, stat_out_ptr } => {
                handled(self.dispatch_fs_fstat(fd, stat_out_ptr, requester, rt))
            }
            Lv2Request::FsStat {
                path_ptr,
                stat_out_ptr,
            } => handled(self.dispatch_fs_stat(path_ptr, stat_out_ptr, requester, rt)),
            Lv2Request::FsOpendir {
                path_ptr,
                fd_out_ptr,
            } => handled(self.dispatch_fs_opendir(path_ptr, fd_out_ptr, requester, rt, tick)),
            Lv2Request::FsReaddir {
                fd,
                dirent_out_ptr,
                nread_out_ptr,
            } => {
                handled(self.dispatch_fs_readdir(fd, dirent_out_ptr, nread_out_ptr, requester, rt))
            }
            Lv2Request::FsClosedir { fd } => handled(self.dispatch_fs_closedir(fd)),
            Lv2Request::FsWrite {
                fd,
                buf_ptr,
                size,
                nwrite_ptr,
            } => handled(self.dispatch_fs_write(fd, buf_ptr, size, nwrite_ptr, requester, rt)),
            Lv2Request::MutexCreate { id_ptr, attr_ptr } => {
                handled(self.dispatch_mutex_create(id_ptr, attr_ptr, requester, rt, tick))
            }
            Lv2Request::MutexDestroy { mutex_id } => handled(self.dispatch_mutex_destroy(mutex_id)),
            Lv2Request::MutexLock { mutex_id, .. } => {
                handled(self.dispatch_mutex_lock(mutex_id, requester))
            }
            Lv2Request::MutexUnlock { mutex_id } => {
                handled(self.dispatch_mutex_unlock(mutex_id, requester))
            }
            Lv2Request::MutexTryLock { mutex_id } => {
                handled(self.dispatch_mutex_trylock(mutex_id, requester))
            }
            Lv2Request::SemaphoreCreate {
                id_ptr,
                attr_ptr,
                initial,
                max,
            } => handled(
                self.dispatch_semaphore_create(id_ptr, attr_ptr, initial, max, requester, rt, tick),
            ),
            Lv2Request::SemaphoreDestroy { id } => handled(self.dispatch_semaphore_destroy(id)),
            Lv2Request::SemaphoreWait { id, .. } => {
                handled(self.dispatch_semaphore_wait(id, requester))
            }
            Lv2Request::SemaphorePost { id, val } => handled(self.dispatch_semaphore_post(id, val)),
            Lv2Request::SemaphoreTryWait { id } => handled(self.dispatch_semaphore_trywait(id)),
            Lv2Request::SemaphoreGetValue { id, out_ptr } => {
                handled(self.dispatch_semaphore_get_value(id, out_ptr, requester, tick))
            }
            Lv2Request::EventQueueCreate {
                id_ptr,
                attr_ptr,
                key,
                size,
            } => handled(
                self.dispatch_event_queue_create(id_ptr, attr_ptr, key, size, requester, rt),
            ),
            Lv2Request::EventQueueDestroy { queue_id, mode } => {
                handled(self.dispatch_event_queue_destroy(queue_id, mode))
            }
            Lv2Request::EventQueueReceive {
                queue_id, out_ptr, ..
            } => handled(self.dispatch_event_queue_receive(queue_id, out_ptr, requester, tick)),
            Lv2Request::UartInitialize => handled(self.dispatch_uart_initialize(requester)),
            Lv2Request::UartReceive {
                buf_ptr,
                size,
                mode,
            } => handled(self.dispatch_uart_receive(buf_ptr, size, mode, requester, rt, tick)),
            Lv2Request::UartSend {
                buf_ptr,
                size,
                mode,
            } => handled(self.dispatch_uart_send(buf_ptr, size, mode, requester, rt, tick)),
            Lv2Request::UartGetParams { params_ptr } => {
                handled(self.dispatch_uart_get_params(params_ptr, requester, rt, tick))
            }
            Lv2Request::UsbdInitialize { handle_ptr } => {
                handled(self.dispatch_usbd_initialize(handle_ptr, requester, tick))
            }
            Lv2Request::UsbdFinalize { handle } => {
                handled(self.dispatch_usbd_finalize(handle, requester, tick))
            }
            Lv2Request::UsbdGetDeviceList { handle, .. } => {
                handled(self.dispatch_usbd_get_device_list(handle))
            }
            Lv2Request::UsbdGetDescriptor {
                handle, desc_ptr, ..
            } => handled(self.dispatch_usbd_get_descriptor(handle, desc_ptr)),
            Lv2Request::UsbdGetDescriptorSize { handle, .. }
            | Lv2Request::UsbdOpenPipe { handle, .. }
            | Lv2Request::UsbdOpenDefaultPipe { handle, .. }
            | Lv2Request::UsbdClosePipe { handle, .. } => {
                handled(self.dispatch_usbd_no_device(handle))
            }
            Lv2Request::UsbdRegisterLdd {
                handle,
                product_ptr,
                product_len,
            } => handled(self.dispatch_usbd_register_ldd(handle, product_ptr, product_len, rt)),
            Lv2Request::UsbdUnregisterLdd {
                handle,
                product_ptr,
                product_len,
            } => handled(self.dispatch_usbd_unregister_ldd(handle, product_ptr, product_len, rt)),
            Lv2Request::UsbdReceiveEvent {
                handle,
                arg1_ptr,
                arg2_ptr,
                arg3_ptr,
            } => handled(self.dispatch_usbd_receive_event(
                handle,
                [arg1_ptr, arg2_ptr, arg3_ptr],
                requester,
                rt,
            )),
            Lv2Request::UsbdDetectEvent => handled(self.dispatch_usbd_detect_event()),
            Lv2Request::ConfigOpen {
                equeue_id,
                out_handle_ptr,
            } => handled(self.dispatch_config_open(equeue_id, out_handle_ptr, requester, tick)),
            Lv2Request::ConfigClose { handle } => handled(self.dispatch_config_close(handle)),
            Lv2Request::ConfigGetServiceEvent {
                handle,
                event_id,
                dst_ptr,
                size,
            } => handled(self.dispatch_config_get_service_event(
                handle, event_id, dst_ptr, size, requester, tick,
            )),
            Lv2Request::ConfigAddServiceListener {
                handle,
                service_id,
                min_verbosity,
                in_ptr,
                size,
                listener_type,
                out_listener_ptr,
            } => handled(self.dispatch_config_add_service_listener(
                handle,
                crate::host::config::ListenerSpec {
                    service_id,
                    min_verbosity,
                    in_ptr,
                    size,
                    listener_type,
                },
                out_listener_ptr,
                requester,
                rt,
                tick,
            )),
            Lv2Request::ConfigRemoveServiceListener { handle, listener } => {
                handled(self.dispatch_config_remove_service_listener(handle, listener))
            }
            Lv2Request::ConfigRegisterService {
                handle,
                service_id,
                user_id,
                verbosity,
                data_ptr,
                size,
                out_service_ptr,
            } => handled(self.dispatch_config_register_service(
                handle,
                crate::host::config::ServiceSpec {
                    service_id,
                    user_id,
                    verbosity,
                    data_ptr,
                    size,
                },
                out_service_ptr,
                requester,
                rt,
                tick,
            )),
            Lv2Request::ConfigUnregisterService { handle, service } => {
                handled(self.dispatch_config_unregister_service(handle, service, requester))
            }
            Lv2Request::EventPortSend {
                port_id,
                data1,
                data2,
                data3,
            } => handled(self.dispatch_event_port_send(port_id, data1, data2, data3)),
            Lv2Request::EventQueueTryReceive {
                queue_id,
                event_array,
                size,
                count_out,
            } => handled(self.dispatch_event_queue_tryreceive(
                queue_id,
                event_array,
                size,
                count_out,
                requester,
                tick,
            )),
            Lv2Request::EventFlagCreate {
                id_ptr,
                attr_ptr,
                init,
            } => handled(
                self.dispatch_event_flag_create(id_ptr, attr_ptr, init, requester, rt, tick),
            ),
            Lv2Request::EventFlagDestroy { id } => handled(self.dispatch_event_flag_destroy(id)),
            Lv2Request::EventFlagWait {
                id,
                bits,
                mode,
                result_ptr,
                ..
            } => {
                handled(self.dispatch_event_flag_wait(id, bits, mode, result_ptr, requester, tick))
            }
            Lv2Request::EventFlagTryWait {
                id,
                bits,
                mode,
                result_ptr,
            } => handled(
                self.dispatch_event_flag_trywait(id, bits, mode, result_ptr, requester, tick),
            ),
            Lv2Request::EventFlagSet { id, bits } => {
                handled(self.dispatch_event_flag_set(id, bits))
            }
            Lv2Request::EventFlagClear { id, bits } => {
                handled(self.dispatch_event_flag_clear(id, bits))
            }
            Lv2Request::EventFlagCancel { id, num_ptr } => {
                handled(self.dispatch_event_flag_cancel(id, num_ptr, requester, tick))
            }
            Lv2Request::EventFlagGet { id, flags_ptr } => {
                handled(self.dispatch_event_flag_get(id, flags_ptr, requester, tick))
            }
            Lv2Request::CondCreate {
                id_ptr,
                mutex_id,
                attr_ptr,
            } => {
                handled(self.dispatch_cond_create(id_ptr, mutex_id, attr_ptr, requester, rt, tick))
            }
            Lv2Request::CondDestroy { id } => handled(self.dispatch_cond_destroy(id)),
            Lv2Request::CondWait { id, .. } => handled(self.dispatch_cond_wait(id, requester, rt)),
            Lv2Request::CondSignal { id } => handled(self.dispatch_cond_signal(id)),
            Lv2Request::CondSignalAll { id } => handled(self.dispatch_cond_signal_all(id)),
            Lv2Request::CondSignalTo { id, target_thread } => {
                handled(self.dispatch_cond_signal_to(id, target_thread))
            }
            Lv2Request::LwCondCreate {
                id_ptr, lwmutex_id, ..
            } => handled(self.dispatch_lwcond_create(id_ptr, lwmutex_id, requester, tick)),
            Lv2Request::LwCondDestroy { id } => handled(self.dispatch_lwcond_destroy(id)),
            Lv2Request::LwCondQueueWait { id, lwmutex_id, .. } => {
                handled(self.dispatch_lwcond_queue_wait(id, lwmutex_id, requester))
            }
            Lv2Request::LwCondSignal {
                id,
                lwmutex_id,
                ppu_thread_id,
                mode,
            } => handled(self.dispatch_lwcond_signal(id, lwmutex_id, ppu_thread_id, mode)),
            Lv2Request::LwCondSignalAll {
                id,
                lwmutex_id,
                mode,
            } => handled(self.dispatch_lwcond_signal_all(id, lwmutex_id, mode)),
            Lv2Request::MemoryAllocate {
                size,
                flags,
                alloc_addr_ptr,
            } => {
                handled(self.dispatch_memory_allocate(size, flags, alloc_addr_ptr, requester, tick))
            }
            Lv2Request::MemoryFree { addr } => handled(self.dispatch_memory_free(addr)),
            Lv2Request::MemoryContainerCreate { cid_ptr, size } => handled(
                self.dispatch_memory_container_create(cid_ptr, size, false, requester, tick),
            ),
            Lv2Request::MemoryAllocateFromContainer {
                size,
                cid,
                flags,
                alloc_addr_ptr,
            } => handled(self.dispatch_memory_allocate_from_container(
                size,
                cid,
                flags,
                alloc_addr_ptr,
                requester,
                tick,
            )),
            Lv2Request::PpuThreadYield => handled(self.dispatch_ppu_thread_yield()),
            Lv2Request::PpuThreadStart { target } => {
                handled(self.dispatch_ppu_thread_start(target))
            }
            Lv2Request::TimeGetTimebaseFrequency => {
                handled(self.dispatch_time_get_timebase_frequency())
            }
            Lv2Request::TimeGetTimezone {
                timezone_ptr,
                summer_time_ptr,
            } => Lv2Answer::stubbed_ok(
                TIMEZONE,
                self.dispatch_time_get_timezone(timezone_ptr, summer_time_ptr, requester, tick),
            ),
            Lv2Request::MemoryGetUserMemorySize { mem_info_ptr } => Lv2Answer::stubbed_ok(
                USER_MEMORY,
                self.dispatch_memory_get_user_memory_size(mem_info_ptr, requester, tick),
            ),
            Lv2Request::TimeGetCurrentTime { sec_ptr, nsec_ptr } => {
                handled(self.dispatch_time_get_current_time(sec_ptr, nsec_ptr, requester, tick))
            }
            Lv2Request::PpuThreadExit { exit_value } => {
                handled(self.dispatch_ppu_thread_exit(exit_value, requester))
            }
            Lv2Request::PpuThreadCreate {
                id_ptr,
                param_ptr,
                arg,
                unk,
                priority,
                stacksize,
                flags,
                threadname_ptr,
            } => handled(self.dispatch_ppu_thread_create_with_flag_log(
                id_ptr,
                param_ptr,
                arg,
                unk,
                priority,
                stacksize,
                flags,
                threadname_ptr,
                requester,
                rt,
            )),
            Lv2Request::PpuThreadJoin {
                target,
                status_out_ptr,
            } => handled(self.dispatch_ppu_thread_join(target, status_out_ptr, requester, tick)),
            Lv2Request::SysRsxMemoryAllocate {
                mem_handle_ptr,
                mem_addr_ptr,
                size,
                flags,
                a5,
                a6,
                a7,
            } => handled(self.dispatch_sys_rsx_memory_allocate(
                mem_handle_ptr,
                mem_addr_ptr,
                size,
                [flags, a5, a6, a7],
                requester,
                tick,
            )),
            Lv2Request::SysRsxMemoryFree { mem_handle } => Lv2Answer::stubbed_ok(
                RSX_MEMORY_FREE,
                self.dispatch_sys_rsx_memory_free(mem_handle),
            ),
            Lv2Request::SysRsxContextAllocate {
                context_id_ptr,
                lpar_dma_control_ptr,
                lpar_driver_info_ptr,
                lpar_reports_ptr,
                mem_ctx,
                system_mode,
            } => handled(self.dispatch_sys_rsx_context_allocate(
                context_id_ptr,
                lpar_dma_control_ptr,
                lpar_driver_info_ptr,
                lpar_reports_ptr,
                mem_ctx,
                system_mode,
                requester,
                tick,
            )),
            Lv2Request::SysRsxContextFree { context_id } => Lv2Answer::stubbed_ok(
                RSX_CONTEXT_FREE,
                self.dispatch_sys_rsx_context_free(context_id),
            ),
            Lv2Request::SysRsxContextAttribute {
                context_id,
                package_id,
                a3,
                a4,
                a5,
                a6,
            } => handled(self.dispatch_sys_rsx_context_attribute(
                context_id, package_id, a3, a4, a5, a6, requester, tick, rt,
            )),
            Lv2Request::SysRsxContextIomap {
                context_id,
                io,
                ea,
                size,
                flags,
            } => handled(self.dispatch_sys_rsx_context_iomap(context_id, io, ea, size, flags)),
            Lv2Request::SysRsxDeviceMap {
                dev_addr_ptr,
                a2_ptr,
                dev_id,
            } => handled(self.dispatch_sys_rsx_device_map(
                dev_addr_ptr,
                a2_ptr,
                dev_id,
                requester,
                tick,
            )),
            Lv2Request::SsAccessControlEngine { pkg_id, a2, .. } => {
                handled(self.dispatch_ss_access_control_engine(pkg_id, a2, requester, tick))
            }
            // Both liblv2.sprx wrappers pass the path in argument 0.
            Lv2Request::Unsupported {
                number: syscall::SYS_PRX_LOAD_MODULE,
                args,
            } => handled(self.resolve_prx_load(syscall::SYS_PRX_LOAD_MODULE, args[0], rt)),
            Lv2Request::Unsupported {
                number: syscall::SYS_PRX_LOAD_MODULE_ON_MEMCONTAINER,
                args,
            } => handled(self.resolve_prx_load(
                syscall::SYS_PRX_LOAD_MODULE_ON_MEMCONTAINER,
                args[0],
                rt,
            )),
            Lv2Request::Unsupported {
                number: syscall::SYS_PRX_START_MODULE,
                args,
            } => handled(self.dispatch_prx_start_module(args, requester, rt, tick)),
            Lv2Request::Unsupported {
                number: syscall::SYS_PRX_STOP_MODULE,
                args,
            } => handled(self.dispatch_prx_stop_module(args, requester, rt, tick)),
            Lv2Request::Unsupported {
                number: syscall::SYS_PRX_UNLOAD_MODULE,
                args,
            } => handled(self.dispatch_prx_unload_module(args)),
            Lv2Request::Unsupported {
                number: syscall::TTY_READ,
                ..
            } => handled(self.dispatch_tty_read()),
            Lv2Request::Unsupported {
                number: syscall::UNS_FUNC_462,
                ..
            } => handled(self.dispatch_uns_func_462()),
            Lv2Request::Unsupported {
                number: syscall::SYS_PRX_REGISTER_MODULE,
                args,
            } => handled(self.dispatch_prx_register_module(args, requester, rt, tick)),
            Lv2Request::Unsupported {
                number: syscall::SYS_PRX_REGISTER_LIBRARY,
                args,
            } => handled(self.dispatch_prx_register_library(args, rt)),
            Lv2Request::Unsupported {
                number: syscall::PPU_THREAD_SET_PRIORITY,
                args,
            } => handled(self.dispatch_ppu_thread_set_priority(args, requester)),
            Lv2Request::Unsupported {
                number: syscall::PPU_THREAD_GET_PRIORITY,
                args,
            } => handled(self.dispatch_ppu_thread_get_priority(args, requester, tick)),
            Lv2Request::Unsupported {
                number: syscall::SYS_PRX_GET_MODULE_LIST,
                args,
            } => handled(self.dispatch_prx_get_module_list(args, requester, rt, tick)),
            Lv2Request::Unsupported {
                number: syscall::SYS_PRX_GET_MODULE_ID_BY_NAME,
                args,
            } => handled(self.dispatch_prx_get_module_id_by_name(args, rt)),
            Lv2Request::Unsupported {
                number: syscall::EVENT_PORT_CONNECT_LOCAL,
                args,
            } => handled(self.dispatch_event_port_connect_local(args)),
            Lv2Request::Unsupported {
                number: syscall::EVENT_PORT_CONNECT_IPC,
                args,
            } => handled(self.dispatch_event_port_connect_ipc(args)),
            Lv2Request::Unsupported {
                number: syscall::EVENT_PORT_DISCONNECT,
                args,
            } => handled(self.dispatch_event_port_disconnect(args)),
            Lv2Request::Unsupported {
                number: syscall::GAMEPAD_YCON_IF,
                ..
            } => Lv2Answer::stubbed(YCON, self.dispatch_gamepad_ycon_if()),
            Lv2Request::Unsupported {
                number: syscall::HID_IS_ROOT,
                args,
            } => handled(self.dispatch_hid_is_root(args[0], requester)),
            Lv2Request::Unsupported {
                number: syscall::RSX_ATTRIBUTE,
                ..
            } => Lv2Answer::stubbed(RSX_ATTRIBUTE, self.dispatch_rsx_attribute()),
            Lv2Request::Unsupported {
                number: syscall::MEMORY_CONTAINER_CREATE_324,
                args,
            } => handled(self.dispatch_memory_container_create_324(args, requester, tick)),
            Lv2Request::Unsupported {
                number: syscall::MEMORY_CONTAINER_DESTROY,
                args,
            } => handled(self.dispatch_memory_container_destroy(args)),
            Lv2Request::Unsupported {
                number: syscall::MMAPPER_FREE_SHARED_MEMORY,
                args,
            } => handled(self.dispatch_mmapper_free_shared_memory(args)),
            Lv2Request::Unsupported {
                number: syscall::MMAPPER_ALLOCATE_ADDRESS,
                args,
            } => handled(self.dispatch_mmapper_allocate_address(args, requester, tick)),
            Lv2Request::Unsupported {
                number: syscall::SPU_IMAGE_CLOSE,
                args,
            } => handled(self.dispatch_spu_image_close(args, rt)),
            Lv2Request::Unsupported {
                number: syscall::MMAPPER_FREE_ADDRESS,
                args,
            } => handled(self.dispatch_mmapper_free_address(args, requester)),
            Lv2Request::Unsupported {
                number: syscall::MMAPPER_MAP_SHARED_MEMORY,
                args,
            } => handled(self.dispatch_mmapper_map_shared_memory(args, requester, rt, tick)),
            Lv2Request::Unsupported {
                number: syscall::MMAPPER_UNMAP_SHARED_MEMORY,
                args,
            } => handled(self.dispatch_mmapper_unmap_shared_memory(args, requester, tick)),
            Lv2Request::Unsupported {
                number: syscall::MMAPPER_SEARCH_AND_MAP,
                args,
            } => handled(self.dispatch_mmapper_search_and_map(args, requester, rt, tick)),
            Lv2Request::Unsupported {
                number: syscall::MMAPPER_ALLOCATE_SHARED_MEMORY_FROM_CONTAINER,
                args,
            } => handled(
                self.dispatch_mmapper_allocate_shared_memory_from_container(args, requester, tick),
            ),
            Lv2Request::Unsupported {
                number: syscall::MMAPPER_ALLOCATE_SHARED_MEMORY_EXT,
                args,
            } => {
                handled(self.dispatch_mmapper_allocate_shared_memory_ext(args, requester, rt, tick))
            }
            Lv2Request::Unsupported {
                number: syscall::MMAPPER_ALLOCATE_SHARED_MEMORY,
                args,
            } => handled(self.dispatch_mmapper_allocate_shared_memory(args, requester, tick)),
            Lv2Request::ProcessExit { code } => {
                handled(self.dispatch_process_exit(code, requester))
            }
            Lv2Request::ProcessExit2 {
                code,
                arg_ptr,
                arg_size,
                arg4,
            } => handled(self.dispatch_process_exit2(code, arg_ptr, arg_size, arg4, requester, rt)),
            Lv2Request::ProcessSpawn {
                pid_out_ptr,
                prio,
                flags,
                block_ptr,
                block_size,
                data_word,
                unconsumed,
            } => handled(self.dispatch_process_spawn(
                pid_out_ptr,
                prio,
                flags,
                block_ptr,
                block_size,
                data_word,
                unconsumed,
                requester,
                rt,
            )),
            Lv2Request::ProcessGetStatus { pid } => handled(self.dispatch_process_get_status(pid)),
            Lv2Request::ProcessGetPid => handled(self.dispatch_process_get_pid(requester)),
            Lv2Request::ProcessGetPpid => handled(self.dispatch_process_get_ppid(requester)),
            Lv2Request::ProcessGetPpuGuid => {
                Lv2Answer::stubbed(GUID, self.dispatch_process_get_ppu_guid())
            }
            Lv2Request::ProcessIsStack { addr } => handled(self.dispatch_process_is_stack(addr)),
            Lv2Request::ProcessIsSpuLockLineReservationAddress { addr, flags } => {
                handled(self.dispatch_process_is_spu_lock_line_reservation_address(addr, flags))
            }
            Lv2Request::SpuInitialize {
                max_usable_spu,
                max_raw_spu,
            } => handled(self.dispatch_spu_initialize(max_usable_spu, max_raw_spu, requester)),
            Lv2Request::RawSpuCreate { id_ptr, .. } => {
                handled(self.dispatch_raw_spu_create(id_ptr, requester, rt, tick))
            }
            Lv2Request::RawSpuDestroy { id } => handled(self.dispatch_raw_spu_destroy(id)),
            Lv2Request::RawSpuCreateInterruptTag {
                id, class, tag_ptr, ..
            } => handled(
                self.dispatch_raw_spu_create_interrupt_tag(id, class, tag_ptr, requester, rt, tick),
            ),
            Lv2Request::RawSpuSetIntMask { id, class, mask } => {
                handled(self.dispatch_raw_spu_set_int_mask(id, class, mask))
            }
            Lv2Request::RawSpuGetIntMask {
                id,
                class,
                mask_ptr,
            } => handled(
                self.dispatch_raw_spu_get_int_mask(id, class, mask_ptr, requester, rt, tick),
            ),
            Lv2Request::RawSpuSetIntStat { id, class, stat } => {
                handled(self.dispatch_raw_spu_set_int_stat(id, class, stat))
            }
            Lv2Request::RawSpuGetIntStat {
                id,
                class,
                stat_ptr,
            } => handled(
                self.dispatch_raw_spu_get_int_stat(id, class, stat_ptr, requester, rt, tick),
            ),
            Lv2Request::RawSpuReadPuintMb { id, value_ptr } => {
                handled(self.dispatch_raw_spu_read_puint_mb(id, value_ptr, rt))
            }
            Lv2Request::RawSpuSetSpuCfg { id, value } => {
                handled(self.dispatch_raw_spu_set_spu_cfg(id, value))
            }
            Lv2Request::RawSpuGetSpuCfg { id, value_ptr } => {
                handled(self.dispatch_raw_spu_get_spu_cfg(id, value_ptr, requester, rt, tick))
            }
            Lv2Request::RawSpuRecoverPageFault { id } => {
                handled(self.dispatch_raw_spu_recover_page_fault(id))
            }
            Lv2Request::ProcessGetNumberOfObject {
                class_id,
                count_out_ptr,
            } => handled(self.dispatch_process_get_number_of_object(
                class_id,
                count_out_ptr,
                requester,
                tick,
            )),
            Lv2Request::ProcessGetSdkVersion {
                pid,
                version_out_ptr,
            } => {
                if pid != self.state.processes.process_of_unit(requester) {
                    self.assume(Gap::not_modelled(
                        System::Lv2,
                        "the SDK version of another process",
                    ));
                }
                handled(self.dispatch_process_get_sdk_version(version_out_ptr, requester, tick))
            }
            Lv2Request::ProcessGetParamsfo { buf_ptr } => {
                handled(self.dispatch_process_get_paramsfo(buf_ptr, requester, tick))
            }
            Lv2Request::TimerCreate { id_ptr } => {
                Lv2Answer::stubbed_ok(TIMER, self.dispatch_timer_create(id_ptr, requester, tick))
            }
            Lv2Request::TimerDestroy { id } => {
                Lv2Answer::stubbed_ok(TIMER, self.dispatch_timer_destroy(id))
            }
            Lv2Request::RwlockCreate { id_ptr, .. } => {
                Lv2Answer::stubbed_ok(RWLOCK, self.dispatch_rwlock_create(id_ptr, requester, tick))
            }
            Lv2Request::RwlockDestroy { id } => {
                Lv2Answer::stubbed_ok(RWLOCK, self.dispatch_rwlock_destroy(id))
            }
            Lv2Request::EventPortCreate {
                id_ptr,
                port_type,
                name,
            } => handled(self.dispatch_event_port_create(
                id_ptr,
                u64::from(port_type),
                name,
                requester,
                tick,
            )),
            Lv2Request::EventPortDestroy { id } => handled(self.dispatch_event_port_destroy(id)),
            Lv2Request::Hypercall { lev, r11, args } => Lv2Answer::missing(
                RESERVED_LEV,
                self.dispatch_hypercall_rejection(lev.get(), r11, args),
            ),
            // The kernel gives the same error, as the `lv2_syscall_bound`
            // capture shows.
            Lv2Request::NoSuchSyscall { number, args } => {
                handled(self.dispatch_no_such_syscall(number, args))
            }
            Lv2Request::Unsupported { number, args } => Lv2Answer::missing(
                system_call_gap(number),
                self.dispatch_unsupported_default(number, args, tick),
            ),
            Lv2Request::Malformed {
                number,
                reason,
                args,
            } => Lv2Answer::stubbed(
                WIDE_ARGUMENT,
                self.dispatch_malformed_rejection(number, reason, args),
            ),
            Lv2Request::UnresolvedImport { nid } => Lv2Answer::missing(
                import_gap(nid),
                self.dispatch_unresolved_import(nid, requester),
            ),
        }
    }
}
