use std::num::NonZeroU8;

/// Typed LV2 syscall request decoded from PPU `sc` GPR state.
///
/// The derived [`Lv2RequestKind`] discriminant enum backs the per-arm
/// fidelity map in [`crate::request::fidelity`]; adding a variant here
/// fails to compile until that map tags it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, strum::EnumDiscriminants)]
#[strum_discriminants(
    name(Lv2RequestKind),
    derive(strum::VariantArray, strum::IntoStaticStr)
)]
pub enum Lv2Request {
    /// `sys_spu_image_open`.
    SpuImageOpen {
        /// In: SPU image struct pointer.
        img_ptr: u32,
        /// In: path string pointer.
        path_ptr: u32,
    },
    /// `sys_spu_image_import`. Register the `size` bytes at `img_ptr`
    /// in [`crate::image::ContentStore`] under a synthetic
    /// path-string and write the resulting handle into the SPU image
    /// struct at `handle_out`.
    SpuImageImport {
        /// Out: SPU image struct pointer (16 bytes, BE).
        handle_out: u32,
        /// In: raw SPU ELF bytes pointer.
        img_ptr: u32,
        /// In: byte length of the raw SPU ELF. `sys_spu_image_import`
        /// takes `size_t size`; the full u64 is preserved at
        /// classification, dispatcher caps against the 256 KiB SPU
        /// local-store limit.
        size: u64,
        /// In: image type tag; recorded in the synthetic path.
        type_id: u32,
    },
    /// `sys_spu_thread_group_create`.
    SpuThreadGroupCreate {
        /// Out: group id.
        id_ptr: u32,
        /// In: thread count.
        num_threads: u32,
        /// In: group priority. LV2 ABI is signed `int priority`;
        /// classify validates sign extension before constructing the
        /// variant.
        priority: i32,
        /// In: attribute struct pointer.
        attr_ptr: u32,
    },
    /// `sys_spu_thread_initialize`.
    SpuThreadInitialize {
        /// Out: thread id.
        thread_ptr: u32,
        /// In: parent group id.
        group_id: u32,
        /// In: index within the group.
        thread_num: u32,
        /// In: SPU image pointer.
        img_ptr: u32,
        /// In: attribute struct pointer.
        attr_ptr: u32,
        /// In: argument struct pointer.
        arg_ptr: u32,
    },
    /// `sys_spu_thread_group_start`.
    SpuThreadGroupStart {
        /// In: group id.
        group_id: u32,
    },
    /// `sys_spu_thread_group_destroy`. LV2 rejects with CELL_EBUSY
    /// while the group is still running; the title must terminate or
    /// join before destroying.
    SpuThreadGroupDestroy {
        /// In: group id.
        id: u32,
    },
    /// `sys_spu_thread_group_join`.
    SpuThreadGroupJoin {
        /// In: group id.
        group_id: u32,
        /// Out: cause word.
        cause_ptr: u32,
        /// Out: status word.
        status_ptr: u32,
    },
    /// Distinct from [`Self::SpuThreadGroupJoin`]: 178 takes an
    /// in-param status, 177 takes two out-pointers.
    SpuThreadGroupTerminate {
        /// In: group id.
        group_id: u32,
        /// In: termination value.
        value: i32,
    },
    /// `sys_spu_thread_group_suspend`.
    SpuThreadGroupSuspend {
        /// In: group id.
        group_id: u32,
    },
    /// `sys_spu_thread_group_resume`.
    SpuThreadGroupResume {
        /// In: group id.
        group_id: u32,
    },
    /// `sys_spu_thread_group_yield`.
    SpuThreadGroupYield {
        /// In: group id.
        group_id: u32,
    },
    /// `sys_spu_thread_group_set_priority`.
    SpuThreadGroupSetPriority {
        /// In: group id.
        group_id: u32,
        /// In: the new priority; LV2 ABI is signed `int priority`.
        priority: i32,
    },
    /// `sys_spu_thread_group_get_priority`.
    SpuThreadGroupGetPriority {
        /// In: group id.
        group_id: u32,
        /// Out: the group's priority word.
        priority_ptr: u32,
    },
    /// `sys_spu_thread_write_ls`.
    SpuThreadWriteLs {
        /// In: target SPU thread id.
        thread_id: u32,
        /// In: local-store address: the low 32 bits of the argument,
        /// which are all the kernel reads.
        lsa: u32,
        /// In: the value; the write takes its low `size` bytes.
        value: u64,
        /// In: the write's size in bytes.
        size: u64,
    },
    /// `sys_spu_thread_read_ls`.
    SpuThreadReadLs {
        /// In: target SPU thread id.
        thread_id: u32,
        /// In: local-store address: the low 32 bits of the argument,
        /// which are all the kernel reads.
        lsa: u32,
        /// Out: the 64-bit value word.
        value_ptr: u32,
        /// In: the read's size in bytes.
        size: u64,
    },
    /// `sys_spu_thread_get_exit_status`.
    SpuThreadGetExitStatus {
        /// In: SPU thread id.
        thread_id: u32,
        /// Out: the status the thread gave `sys_spu_thread_exit`.
        status_ptr: u32,
    },
    /// `sys_spu_thread_set_argument`.
    SpuThreadSetArgument {
        /// In: SPU thread id.
        thread_id: u32,
        /// In: the 32-byte `sys_spu_thread_argument` block.
        arg_ptr: u32,
    },
    /// `nsec` lies in `0..=999_999_999`.
    TimeGetCurrentTime {
        /// Out: seconds.
        sec_ptr: u32,
        /// Out: nanoseconds.
        nsec_ptr: u32,
    },
    /// `sys_time_get_timebase_frequency`.
    TimeGetTimebaseFrequency,
    /// CellGov is host-time-free, so both slots receive zero
    /// (UTC, no DST).
    TimeGetTimezone {
        /// Out: timezone offset.
        timezone_ptr: u32,
        /// Out: summer-time flag.
        summer_time_ptr: u32,
    },
    /// `sys_tty_write`.
    TtyWrite {
        /// In: tty fd.
        fd: u32,
        /// In: buffer pointer.
        buf_ptr: u32,
        /// In: byte count.
        len: u32,
        /// Out: bytes written.
        nwritten_ptr: u32,
    },
    /// `sys_spu_thread_write_in_mbox`.
    SpuThreadWriteMb {
        /// In: target SPU thread id.
        thread_id: u32,
        /// In: mailbox value.
        value: u32,
    },
    /// `sys_spu_thread_write_snr`.
    SpuThreadWriteSnr {
        /// In: target SPU thread id.
        thread_id: u32,
        /// In: 0 for signal-notification register 1, 1 for register 2.
        number: u32,
        /// In: the value written.
        value: u32,
    },
    /// `sys_spu_thread_set_spu_cfg`.
    SpuThreadSetSpuCfg {
        /// In: target SPU thread id.
        thread_id: u32,
        /// In: the configuration; bit 0 puts register 1 in OR mode and
        /// bit 1 register 2.
        value: u64,
    },
    /// `sys_spu_thread_get_spu_cfg`.
    SpuThreadGetSpuCfg {
        /// In: target SPU thread id.
        thread_id: u32,
        /// Out: the configuration, as a u64.
        value_ptr: u32,
    },
    /// `sys_spu_thread_group_connect_event`.
    SpuThreadGroupConnectEvent {
        /// In: group id.
        group_id: u32,
        /// In: event queue id.
        queue_id: u32,
        /// In: group event type.
        event_type: u32,
    },
    /// `sys_spu_thread_group_disconnect_event`.
    SpuThreadGroupDisconnectEvent {
        /// In: group id.
        group_id: u32,
        /// In: group event type.
        event_type: u32,
    },
    /// `sys_spu_thread_connect_event`.
    SpuThreadConnectEvent {
        /// In: target SPU thread id.
        thread_id: u32,
        /// In: event queue id.
        queue_id: u32,
        /// In: thread event type.
        event_type: u32,
        /// In: SPU event port number.
        port: u32,
    },
    /// `sys_spu_thread_disconnect_event`.
    SpuThreadDisconnectEvent {
        /// In: target SPU thread id.
        thread_id: u32,
        /// In: thread event type.
        event_type: u32,
        /// In: SPU event port number.
        port: u32,
    },
    /// `sys_spu_thread_bind_queue`.
    SpuThreadBindQueue {
        /// In: target SPU thread id.
        thread_id: u32,
        /// In: event queue id.
        queue_id: u32,
        /// In: the number the SPU names the queue by.
        queue_number: u32,
    },
    /// `sys_spu_thread_unbind_queue`.
    SpuThreadUnbindQueue {
        /// In: target SPU thread id.
        thread_id: u32,
        /// In: the number the SPU names the queue by.
        queue_number: u32,
    },
    /// `sys_spu_thread_group_connect_event_all_threads`.
    SpuThreadGroupConnectEventAllThreads {
        /// In: group id.
        group_id: u32,
        /// In: event queue id.
        queue_id: u32,
        /// In: bit `n` set requests port `n`; the lowest free one wins.
        request_mask: u64,
        /// Out: the port taken, one byte.
        port_ptr: u32,
    },
    /// `sys_spu_thread_group_disconnect_event_all_threads`.
    SpuThreadGroupDisconnectEventAllThreads {
        /// In: group id.
        group_id: u32,
        /// In: SPU event port number.
        port: u32,
    },
    /// `sys_mutex_create`.
    MutexCreate {
        /// Out: mutex id.
        id_ptr: u32,
        /// In: attribute struct pointer.
        attr_ptr: u32,
    },
    /// `sys_mutex_destroy`.
    MutexDestroy {
        /// In: mutex id to free.
        mutex_id: u32,
    },
    /// `sys_mutex_lock`; timeout semantics in
    /// [`Lv2Request::wait_timeout_usec`].
    MutexLock {
        /// In: mutex id.
        mutex_id: u32,
        /// In: timeout in microseconds.
        timeout: u64,
    },
    /// `sys_mutex_unlock`.
    MutexUnlock {
        /// In: mutex id.
        mutex_id: u32,
    },
    /// `sys_mutex_trylock`.
    MutexTryLock {
        /// In: mutex id.
        mutex_id: u32,
    },
    /// `sys_semaphore_create`.
    SemaphoreCreate {
        /// Out: semaphore id.
        id_ptr: u32,
        /// In: attribute struct pointer.
        attr_ptr: u32,
        /// In: initial value.
        initial: i32,
        /// In: max value.
        max: i32,
    },
    /// `sys_semaphore_destroy`.
    SemaphoreDestroy {
        /// In: semaphore id.
        id: u32,
    },
    /// `sys_semaphore_wait`; timeout semantics in
    /// [`Lv2Request::wait_timeout_usec`].
    SemaphoreWait {
        /// In: semaphore id.
        id: u32,
        /// In: timeout in microseconds.
        timeout: u64,
    },
    /// `sys_semaphore_post`.
    SemaphorePost {
        /// In: semaphore id.
        id: u32,
        /// In: post count.
        val: i32,
    },
    /// `sys_semaphore_trywait`.
    SemaphoreTryWait {
        /// In: semaphore id.
        id: u32,
    },
    /// `sys_semaphore_get_value`.
    SemaphoreGetValue {
        /// In: semaphore id.
        id: u32,
        /// Out: current value.
        out_ptr: u32,
    },
    /// `sys_event_queue_create`.
    EventQueueCreate {
        /// Out: queue id.
        id_ptr: u32,
        /// In: attribute struct pointer.
        attr_ptr: u32,
        /// In: IPC key.
        key: u64,
        /// In: queue depth.
        size: u32,
    },
    /// `sys_event_queue_destroy`.
    EventQueueDestroy {
        /// In: queue id.
        queue_id: u32,
        /// In: destroy mode; `SYS_EVENT_QUEUE_DESTROY_FORCE` destroys a
        /// queue with parked receivers.
        mode: u32,
    },
    /// The event returns in r4..=r7 (source / data1 / data2 / data3);
    /// `out_ptr` is the dummy pointer the kernel never writes. Timeout
    /// semantics in [`Lv2Request::wait_timeout_usec`].
    EventQueueReceive {
        /// In: queue id.
        queue_id: u32,
        /// In: dummy event pointer, kept for the pending-response
        /// hash; never written.
        out_ptr: u32,
        /// In: timeout in microseconds.
        timeout: u64,
    },
    /// `sys_uart_initialize`: claims the AV manager's virtual UART.
    UartInitialize,
    /// `sys_uart_receive`: reads replies and events from the UART.
    UartReceive {
        /// Out: byte buffer.
        buf_ptr: u32,
        /// In: buffer size in bytes.
        size: u64,
        /// In: 0 = return what is queued, 1 = block until any bytes
        /// are queued. Neither waits for the whole `size`: the call
        /// returns a byte count, and vsh's mode-1 reader takes that
        /// count as it comes. Only its mode-2 sender compares the
        /// count against the length it asked for.
        mode: u32,
    },
    /// `sys_uart_send`: writes PS3AV command packets to the UART.
    UartSend {
        /// In: packet buffer.
        buf_ptr: u32,
        /// In: buffer size in bytes.
        size: u64,
        /// In: 0 = non-blocking chunks, 1 = block, 2 = whole or refuse.
        mode: u32,
    },
    /// `sys_uart_get_params`: reports the two ring sizes.
    UartGetParams {
        /// Out: `rx_buf_size u64, tx_buf_size u64`.
        params_ptr: u32,
    },
    /// `sys_usbd_initialize`: claims a USB host-driver handle.
    UsbdInitialize {
        /// Out: driver handle.
        handle_ptr: u32,
    },
    /// `sys_usbd_finalize`: releases the driver and terminates every
    /// parked event reader.
    UsbdFinalize {
        /// In: driver handle.
        handle: u32,
    },
    /// `sys_usbd_get_device_list`: copies the attached-device records.
    UsbdGetDeviceList {
        /// In: driver handle.
        handle: u32,
        /// Out: 4-byte device records.
        list_ptr: u32,
        /// In: record capacity of `list_ptr`.
        max_devices: u32,
    },
    /// `sys_usbd_get_descriptor_size`.
    UsbdGetDescriptorSize {
        /// In: driver handle.
        handle: u32,
        /// In: device handle.
        device: u32,
    },
    /// `sys_usbd_get_descriptor`.
    UsbdGetDescriptor {
        /// In: driver handle.
        handle: u32,
        /// In: device handle.
        device: u32,
        /// Out: descriptor bytes.
        desc_ptr: u32,
        /// In: capacity of `desc_ptr`.
        desc_size: u32,
    },
    /// `sys_usbd_register_ldd`: names a logical device driver by
    /// product string.
    UsbdRegisterLdd {
        /// In: driver handle.
        handle: u32,
        /// In: product string.
        product_ptr: u32,
        /// In: product string length (a `u16` in the kernel signature).
        product_len: u32,
    },
    /// `sys_usbd_unregister_ldd`.
    UsbdUnregisterLdd {
        /// In: driver handle.
        handle: u32,
        /// In: product string.
        product_ptr: u32,
        /// In: product string length (a `u16` in the kernel signature).
        product_len: u32,
    },
    /// `sys_usbd_open_pipe`: the three unknown middle arguments and
    /// the trailing attributes are not decoded.
    UsbdOpenPipe {
        /// In: driver handle.
        handle: u32,
        /// In: device handle.
        device: u32,
        /// In: endpoint number.
        endpoint: u32,
    },
    /// `sys_usbd_open_default_pipe`.
    UsbdOpenDefaultPipe {
        /// In: driver handle.
        handle: u32,
        /// In: device handle.
        device: u32,
    },
    /// `sys_usbd_close_pipe`.
    UsbdClosePipe {
        /// In: driver handle.
        handle: u32,
        /// In: pipe handle.
        pipe: u32,
    },
    /// `sys_usbd_receive_event`: parks until the driver has an event
    /// for this handle; `sys_usbd_finalize` is the only producer here.
    UsbdReceiveEvent {
        /// In: driver handle.
        handle: u32,
        /// Out: event code (`SYS_USBD_*`), u64.
        arg1_ptr: u32,
        /// Out: event payload, u64.
        arg2_ptr: u32,
        /// Out: event payload, u64.
        arg3_ptr: u32,
    },
    /// `sys_usbd_detect_event`.
    UsbdDetectEvent,
    /// `sys_config_open`: binds a config handle to the event queue
    /// that receives its service events.
    ConfigOpen {
        /// In: event queue id.
        equeue_id: u32,
        /// Out: config handle.
        out_handle_ptr: u32,
    },
    /// `sys_config_close`.
    ConfigClose {
        /// In: config handle.
        handle: u32,
    },
    /// `sys_config_get_service_event`: copies the record behind a
    /// queued service event into the caller's buffer.
    ConfigGetServiceEvent {
        /// In: config handle.
        handle: u32,
        /// In: event id, the low word of the queued event's `data2`.
        event_id: u32,
        /// Out: `sys_config_service_event_t` buffer.
        dst_ptr: u32,
        /// In: buffer size in bytes.
        size: u64,
    },
    /// `sys_config_add_service_listener`.
    ConfigAddServiceListener {
        /// In: config handle.
        handle: u32,
        /// In: service id; user services carry the top bit.
        service_id: u64,
        /// In: lowest service verbosity the listener accepts.
        min_verbosity: u64,
        /// In: listener data buffer.
        in_ptr: u32,
        /// In: listener data size in bytes.
        size: u64,
        /// In: 0 = once, otherwise repeating.
        listener_type: u32,
        /// Out: listener handle.
        out_listener_ptr: u32,
    },
    /// `sys_config_remove_service_listener`.
    ConfigRemoveServiceListener {
        /// In: config handle.
        handle: u32,
        /// In: listener handle.
        listener: u32,
    },
    /// `sys_config_register_service`.
    ConfigRegisterService {
        /// In: config handle.
        handle: u32,
        /// In: service id; user services carry the top bit.
        service_id: u64,
        /// In: caller-chosen id echoed in every event for the service.
        user_id: u64,
        /// In: service verbosity.
        verbosity: u64,
        /// In: service data buffer.
        data_ptr: u32,
        /// In: service data size in bytes.
        size: u64,
        /// Out: service handle.
        out_service_ptr: u32,
    },
    /// `sys_config_unregister_service`.
    ConfigUnregisterService {
        /// In: config handle.
        handle: u32,
        /// In: service handle.
        service: u32,
    },
    /// A port with no binding or a non-1:1 binding routes to ESRCH.
    EventPortSend {
        /// In: port id.
        port_id: u32,
        /// In: event payload data1.
        data1: u64,
        /// In: event payload data2.
        data2: u64,
        /// In: event payload data3.
        data3: u64,
    },
    /// `sys_event_flag_create`.
    EventFlagCreate {
        /// Out: event flag id.
        id_ptr: u32,
        /// In: attribute struct pointer.
        attr_ptr: u32,
        /// In: initial bit pattern.
        init: u64,
    },
    /// `sys_event_flag_destroy`.
    EventFlagDestroy {
        /// In: event flag id.
        id: u32,
    },
    /// `mode` is the whole mode register; the handler maps it to
    /// `EventFlagWaitMode`. Timeout semantics in
    /// [`Lv2Request::wait_timeout_usec`].
    EventFlagWait {
        /// In: event flag id.
        id: u32,
        /// In: bit pattern to wait on.
        bits: u64,
        /// In: raw wait-mode register.
        mode: u64,
        /// Out: matched bit pattern.
        result_ptr: u32,
        /// In: timeout in microseconds.
        timeout: u64,
    },
    /// `sys_event_flag_set`.
    EventFlagSet {
        /// In: event flag id.
        id: u32,
        /// In: bits to set.
        bits: u64,
    },
    /// `sys_event_flag_clear`.
    EventFlagClear {
        /// In: event flag id.
        id: u32,
        /// In: bits to clear.
        bits: u64,
    },
    /// `sys_event_flag_trywait`.
    EventFlagTryWait {
        /// In: event flag id.
        id: u32,
        /// In: bit pattern to wait on.
        bits: u64,
        /// In: raw wait-mode register.
        mode: u64,
        /// Out: matched bit pattern.
        result_ptr: u32,
    },
    /// `num_ptr` may be 0 (NULL) -- the handler treats that as
    /// "discard the count" rather than EFAULT.
    EventFlagCancel {
        /// In: event flag id.
        id: u32,
        /// Out: cancelled-waiter count.
        num_ptr: u32,
    },
    /// `sys_event_flag_get`.
    EventFlagGet {
        /// In: event flag id.
        id: u32,
        /// Out: current bit pattern.
        flags_ptr: u32,
    },
    /// `sys_event_queue_tryreceive`.
    EventQueueTryReceive {
        /// In: queue id.
        queue_id: u32,
        /// Out: event array buffer.
        event_array: u32,
        /// In: array element count.
        size: u32,
        /// Out: events received.
        count_out: u32,
    },
    /// `flags`: 0x400 = 1MB pages, 0x200 = 64KB pages, 0 = 1MB default.
    MemoryAllocate {
        /// In: allocation size in bytes.
        size: u64,
        /// In: page-size flags.
        flags: u64,
        /// Out: allocated address.
        alloc_addr_ptr: u32,
    },
    /// `sys_memory_free`.
    MemoryFree {
        /// In: address to free.
        addr: u32,
    },
    /// `sys_memory_get_user_memory_size`.
    MemoryGetUserMemorySize {
        /// Out: sys_memory_info_t struct.
        mem_info_ptr: u32,
    },
    /// `sys_memory_container_create`.
    MemoryContainerCreate {
        /// Out: container id.
        cid_ptr: u32,
        /// In: container size in bytes.
        size: u64,
    },
    /// `sys_memory_allocate_from_container`: `flags` as for
    /// [`Self::MemoryAllocate`].
    MemoryAllocateFromContainer {
        /// In: allocation size in bytes.
        size: u64,
        /// In: container id from `sys_memory_container_create`.
        cid: u32,
        /// In: page-size flags.
        flags: u64,
        /// Out: allocated address.
        alloc_addr_ptr: u32,
    },
    /// `sys_process_exit`.
    ProcessExit {
        /// In: exit code. `sys_process_exit_with_status` takes
        /// `int32_t status`, so a guest `exit(-1)` arrives as a
        /// sign-extended `0xFFFF_FFFF_FFFF_FFFF` and decodes to
        /// `-1`, not Malformed.
        code: i32,
    },
    /// `_sys_process_spawn` (sc 21) / `sys_process_spawns_a_self2`
    /// (sc 27). Both deliver the marshalled path/argv/envp block
    /// decoded from vsh 0x608950: `{ u64 table_off = 16, u64,
    /// ptr table [(argc+envc+2) x 8B], packed strings }` with
    /// `argv[0]` naming the SELF path.
    ProcessSpawn {
        /// Out: child pid.
        pid_out_ptr: u32,
        /// In: primary thread priority. Signed: both vsh spawn
        /// wrappers sign-extend the word (`extsw`) before the `sc`
        /// (0x608ca4 for sc 21, 0x608b78 for sc 27).
        prio: i32,
        /// In: spawn flags (0x0100_0000 = request-service re-spawn,
        /// 0x1000_0000 = adapter-forced; 0x000FF000 reserved --
        /// vsh's public spawn entry 0x608fd4 rejects nonzero
        /// reserved bits with 0x80010002 before the `sc`).
        flags: u64,
        /// In: marshalled block pointer.
        block_ptr: u32,
        /// In: marshalled block size in bytes.
        block_size: u32,
        /// In: adapter data word (sc 27 r8), 0 when absent (sc 21
        /// has no data-word slot; its r8 rides in `unconsumed`).
        data_word: u64,
        /// In: raw trailing registers carried for witness, not
        /// consumed. sc 27: `[r9, r10]` -- the 64-byte config block
        /// and pair-block pointers its vsh wrapper builds on the
        /// stack (0x608b84/0x608b8c). sc 21: `[r8, r9]` -- the two
        /// values sc 27's wrapper stores into that pair block are
        /// passed by register instead (0x608cb0/0x608cb4); vsh's
        /// public spawn entry 0x608fd4 zeroes both. Nonzero values
        /// are reported via a named invariant-break at dispatch.
        unconsumed: [u64; 2],
    },
    /// `_sys_process_exit2`: exit carrying a `sys_exit2_param`
    /// argv/envp block; non-empty argv requests exitspawn.
    ProcessExit2 {
        /// In: exit status.
        code: i32,
        /// In: `sys_exit2_param` pointer.
        arg_ptr: u32,
        /// In: param block size in bytes.
        arg_size: u32,
        /// In: raw r6 carried for witness, not consumed. The kernel
        /// entry takes a fourth word, and liblv2.prx's syscall-26
        /// wrapper forwards its own r6 into it. Both exitspawn paths
        /// that reach that wrapper pass a live `0x1000_0000`. Nonzero
        /// values are reported via a named invariant-break at
        /// dispatch.
        arg4: u64,
    },
    /// `sys_process_get_status`: the status comes back as the
    /// syscall's return value, so the request carries only `pid`; see
    /// `Lv2Host::dispatch_process_get_status`.
    ProcessGetStatus {
        /// In: target pid.
        pid: u32,
    },
    /// `sys_process_getpid`.
    ProcessGetPid,
    /// `class_id` names one `SYS_*_OBJECT` kernel-object class;
    /// `count_out_ptr` receives a 32-bit BE count.
    ProcessGetNumberOfObject {
        /// In: object class id.
        class_id: u32,
        /// Out: object count.
        count_out_ptr: u32,
    },
    /// `sys_process_getppid`.
    ProcessGetPpid,
    /// `sys_process_get_sdk_version`.
    ProcessGetSdkVersion {
        /// In: target pid (ignored).
        pid: u32,
        /// Out: SDK version word.
        version_out_ptr: u32,
    },
    /// Writes the title's 64-byte PARAM.SFO record to `buf_ptr`.
    ProcessGetParamsfo {
        /// Out: PARAM.SFO record buffer.
        buf_ptr: u32,
    },
    /// `sys_process_get_ppu_guid`.
    ProcessGetPpuGuid,
    /// `sys_timer_create`.
    TimerCreate {
        /// Out: timer id.
        id_ptr: u32,
    },
    /// `sys_timer_destroy`.
    TimerDestroy {
        /// In: timer id.
        id: u32,
    },
    /// `sys_rwlock_create`.
    RwlockCreate {
        /// Out: rwlock id.
        id_ptr: u32,
        /// In: attribute struct pointer.
        attr_ptr: u32,
    },
    /// `sys_rwlock_destroy`.
    RwlockDestroy {
        /// In: rwlock id.
        id: u32,
    },
    /// `sys_event_port_create`.
    EventPortCreate {
        /// Out: port id.
        id_ptr: u32,
        /// In: port type.
        port_type: u32,
        /// In: port name.
        name: u64,
    },
    /// `sys_event_port_destroy`.
    EventPortDestroy {
        /// In: port id.
        id: u32,
    },
    /// Listed for completeness; the sysPrxForUser NID handler does
    /// the region check rather than routing through this variant.
    ProcessIsStack {
        /// In: address to query.
        addr: u32,
    },
    /// `sys_process_is_spu_lock_line_reservation_address`. Asks LV2
    /// whether `addr` falls inside the SPU lock-line reservation range
    /// (`0xE000_0000..=0xFFFF_FFFF`). `flags` is the optional second
    /// argument; LV2 rejects unknown bits.
    ProcessIsSpuLockLineReservationAddress {
        /// In: address to query.
        addr: u32,
        /// In: reservation flags.
        flags: u64,
    },
    /// `sys_spu_initialize`. Announces per-process SPU resource caps
    /// (max usable / max raw). CellGov does not model VSH-side SPU
    /// resource accounting; the dispatcher only validates the cap.
    SpuInitialize {
        /// In: maximum number of usable SPUs.
        max_usable_spu: u32,
        /// In: maximum number of raw SPUs.
        max_raw_spu: u32,
    },
    /// `sys_raw_spu_create`.
    RawSpuCreate {
        /// Out: the new Raw SPU's id word.
        id_ptr: u32,
        /// In: the attribute pointer, which the kernel ignores.
        attr_ptr: u32,
    },
    /// `sys_raw_spu_destroy`.
    RawSpuDestroy {
        /// In: Raw SPU id.
        id: u32,
    },
    /// `sys_raw_spu_create_interrupt_tag`.
    RawSpuCreateInterruptTag {
        /// In: Raw SPU id.
        id: u32,
        /// In: interrupt class.
        class: u32,
        /// In: the hardware thread for the interrupt, which the kernel
        /// ignores.
        hw_thread: u64,
        /// Out: the tag word.
        tag_ptr: u32,
    },
    /// `sys_raw_spu_set_int_mask`.
    RawSpuSetIntMask {
        /// In: Raw SPU id.
        id: u32,
        /// In: interrupt class.
        class: u32,
        /// In: the new mask.
        mask: u64,
    },
    /// `sys_raw_spu_get_int_mask`.
    RawSpuGetIntMask {
        /// In: Raw SPU id.
        id: u32,
        /// In: interrupt class.
        class: u32,
        /// Out: the 64-bit mask word.
        mask_ptr: u32,
    },
    /// `sys_raw_spu_set_int_stat`.
    RawSpuSetIntStat {
        /// In: Raw SPU id.
        id: u32,
        /// In: interrupt class.
        class: u32,
        /// In: the status bits to clear.
        stat: u64,
    },
    /// `sys_raw_spu_get_int_stat`.
    RawSpuGetIntStat {
        /// In: Raw SPU id.
        id: u32,
        /// In: interrupt class.
        class: u32,
        /// Out: the 64-bit status word.
        stat_ptr: u32,
    },
    /// `sys_raw_spu_read_puint_mb`.
    RawSpuReadPuintMb {
        /// In: Raw SPU id.
        id: u32,
        /// Out: the mailbox word.
        value_ptr: u32,
    },
    /// `sys_raw_spu_set_spu_cfg`.
    RawSpuSetSpuCfg {
        /// In: Raw SPU id.
        id: u32,
        /// In: the `SPU_Cfg` value.
        value: u32,
    },
    /// `sys_raw_spu_get_spu_cfg`.
    RawSpuGetSpuCfg {
        /// In: Raw SPU id.
        id: u32,
        /// Out: the `SPU_Cfg` word.
        value_ptr: u32,
    },
    /// `sys_raw_spu_recover_page_fault`.
    RawSpuRecoverPageFault {
        /// In: Raw SPU id.
        id: u32,
    },
    /// `sys_ppu_thread_yield`.
    PpuThreadYield,
    /// `sys_ppu_thread_start`.
    PpuThreadStart {
        /// In: target thread id.
        target: u64,
    },
    /// `sys_ppu_thread_exit`.
    PpuThreadExit {
        /// In: exit value.
        exit_value: u64,
    },
    /// `sys_ppu_thread_join`.
    PpuThreadJoin {
        /// In: target thread id.
        target: u64,
        /// Out: thread status.
        status_out_ptr: u32,
    },
    /// `sys_lwmutex_create`.
    LwMutexCreate {
        /// Out: lwmutex id.
        id_ptr: u32,
        /// In: attribute struct pointer.
        attr_ptr: u32,
    },
    /// `sys_lwmutex_destroy`.
    LwMutexDestroy {
        /// In: lwmutex id.
        id: u32,
    },
    /// `mutex_ptr` is the user-space `sys_lwmutex_t` address. The
    /// raw LV2 syscall does not carry it -- the HLE wrapper does --
    /// so the post-wake handler can update owner / recursive_count /
    /// waiter fields. The raw-syscall path arrives with
    /// `mutex_ptr == 0` and the handler skips the user-struct write.
    /// Timeout semantics in [`Lv2Request::wait_timeout_usec`].
    LwMutexLock {
        /// In: lwmutex id.
        id: u32,
        /// In: user-space sys_lwmutex_t address (HLE only; 0 on raw syscall).
        mutex_ptr: u32,
        /// In: timeout in microseconds.
        timeout: u64,
    },
    /// `sys_lwmutex_unlock`.
    LwMutexUnlock {
        /// In: lwmutex id.
        id: u32,
    },
    /// `sys_lwmutex_trylock`.
    LwMutexTryLock {
        /// In: lwmutex id.
        id: u32,
    },
    /// `cellFsOpen`.
    FsOpen {
        /// In: path string pointer.
        path_ptr: u32,
        /// In: open flags.
        flags: u32,
        /// Out: fd.
        fd_out_ptr: u32,
        /// In: open mode.
        mode: u32,
    },
    /// `cellFsClose`.
    FsClose {
        /// In: fd to close.
        fd: u32,
    },
    /// Reads up to `nbytes` from the fd's offset, advancing it by
    /// the count actually returned. `nread_out_ptr` is u64,
    /// 8-byte-aligned.
    FsRead {
        /// In: fd.
        fd: u32,
        /// Out: read buffer.
        buf_ptr: u32,
        /// In: requested byte count.
        nbytes: u64,
        /// Out: bytes actually read.
        nread_out_ptr: u32,
    },
    /// `whence`: 0 = SEEK_SET, 1 = SEEK_CUR, 2 = SEEK_END; anything
    /// else surfaces as CELL_EINVAL. `pos_out_ptr` is u64, 8-aligned.
    FsLseek {
        /// In: fd.
        fd: u32,
        /// In: signed offset.
        offset: i64,
        /// In: whence selector.
        whence: u32,
        /// Out: resulting position.
        pos_out_ptr: u32,
    },
    /// `stat_out_ptr` receives a 56-byte `CellFsStat`, 8-byte aligned.
    FsFstat {
        /// In: fd.
        fd: u32,
        /// Out: CellFsStat buffer.
        stat_out_ptr: u32,
    },
    /// Path-keyed variant of `FsFstat`; same struct layout.
    FsStat {
        /// In: path string pointer.
        path_ptr: u32,
        /// Out: CellFsStat buffer.
        stat_out_ptr: u32,
    },
    /// `sys_fs_opendir` -- snapshot a host directory's entries
    /// (sorted lexicographically) and allocate a directory fd.
    FsOpendir {
        /// In: path string pointer (NUL-terminated guest UTF-8).
        path_ptr: u32,
        /// Out: u32 directory fd, 4-byte aligned.
        fd_out_ptr: u32,
    },
    /// `sys_fs_readdir` -- copy the next snapshot entry into a
    /// 258-byte `CellFsDirent`, write the byte count to
    /// `nread_out_ptr` (`sizeof(CellFsDirent) = 258` on success;
    /// `0` at EOF).
    FsReaddir {
        /// In: directory fd.
        fd: u32,
        /// Out: CellFsDirent buffer (258 bytes, no required alignment).
        dirent_out_ptr: u32,
        /// Out: u64 byte count, 8-byte aligned.
        nread_out_ptr: u32,
    },
    /// `sys_fs_closedir` -- release a directory fd.
    FsClosedir {
        /// In: directory fd to close.
        fd: u32,
    },
    /// `sys_fs_write` request. The FS model is read-side only, so the
    /// dispatcher answers `CELL_EBADF` for any non-zero write,
    /// whatever mode opened the fd. All four fields reach the
    /// dispatcher intact (no truncation at classification).
    FsWrite {
        /// In: fd.
        fd: u32,
        /// In: buffer pointer.
        buf_ptr: u32,
        /// In: byte count. `sys_fs_write` takes `uint64_t size`;
        /// the full u64 is preserved end-to-end (no clamp).
        size: u64,
        /// Out: bytes written.
        nwrite_ptr: u32,
    },
    /// `sys_cond_create`.
    CondCreate {
        /// Out: cond id.
        id_ptr: u32,
        /// In: associated mutex id.
        mutex_id: u32,
        /// In: attribute struct pointer.
        attr_ptr: u32,
    },
    /// `sys_cond_destroy`.
    CondDestroy {
        /// In: cond id.
        id: u32,
    },
    /// `sys_cond_wait`; timeout semantics in
    /// [`Lv2Request::wait_timeout_usec`].
    CondWait {
        /// In: cond id.
        id: u32,
        /// In: timeout in microseconds.
        timeout: u64,
    },
    /// `sys_cond_signal`.
    CondSignal {
        /// In: cond id.
        id: u32,
    },
    /// `sys_cond_signal_all`.
    CondSignalAll {
        /// In: cond id.
        id: u32,
    },
    /// `sys_cond_signal_to`.
    CondSignalTo {
        /// In: cond id.
        id: u32,
        /// In: target thread id.
        target_thread: u32,
    },
    /// `_sys_lwcond_create`.
    LwCondCreate {
        /// Out: lwcond id.
        id_ptr: u32,
        /// In: kernel id of the lwmutex the lwcond binds.
        lwmutex_id: u32,
        /// In: the user-space `sys_lwcond_t`, which the kernel keeps but
        /// never reads.
        control_ptr: u32,
        /// In: the eight name bytes as one word.
        name: u64,
    },
    /// `_sys_lwcond_destroy`.
    LwCondDestroy {
        /// In: lwcond id.
        id: u32,
    },
    /// `_sys_lwcond_queue_wait`; timeout semantics in
    /// [`Lv2Request::wait_timeout_usec`].
    LwCondQueueWait {
        /// In: lwcond id.
        id: u32,
        /// In: kernel id of the lwmutex the caller holds.
        lwmutex_id: u32,
        /// In: timeout in microseconds.
        timeout: u64,
    },
    /// `_sys_lwcond_signal`.
    LwCondSignal {
        /// In: lwcond id.
        id: u32,
        /// In: kernel id of the bound lwmutex.
        lwmutex_id: u32,
        /// In: the thread to wake, or
        /// `cellgov_ps3_abi::lv2::sync::LWCOND_SIGNAL_ANY_THREAD`.
        ppu_thread_id: u32,
        /// In: a `cellgov_ps3_abi::lv2::sync::lwcond_signal_mode` value.
        mode: u32,
    },
    /// `_sys_lwcond_signal_all`.
    LwCondSignalAll {
        /// In: lwcond id.
        id: u32,
        /// In: kernel id of the bound lwmutex.
        lwmutex_id: u32,
        /// In: a `cellgov_ps3_abi::lv2::sync::lwcond_signal_mode` value.
        mode: u32,
    },
    /// `_sys_ppu_thread_create` (syscall 52). `param_ptr` is the
    /// `ppu_thread_param_t` pointer: `{ u32 entry_opd_ptr; u32 tls; }`.
    /// The dispatcher reads `param_ptr` for the OPD pointer, then
    /// reads that OPD's 8 bytes to recover `{ entry_code, entry_toc }`.
    PpuThreadCreate {
        /// Out: thread id.
        id_ptr: u32,
        /// In: `ppu_thread_param_t` pointer.
        param_ptr: u32,
        /// In: thread argument.
        arg: u64,
        /// In: reserved 4th argument; liblv2.prx's
        /// `sys_ppu_thread_create` wrapper zeroes r6 immediately
        /// before the trap. Witnessed on a nonzero value, never
        /// consumed.
        unk: u64,
        /// In: priority. LV2 ABI is signed `int priority`; classify
        /// validates sign extension before constructing the variant.
        priority: i32,
        /// In: stack size in bytes.
        stacksize: u64,
        /// In: creation flags.
        flags: u64,
        /// In: NUL-terminated thread-name pointer. Names have no
        /// modeled guest-visible surface; the pointer is decoded and
        /// not dereferenced.
        threadname_ptr: u32,
    },
    /// `sys_rsx_memory_allocate`.
    SysRsxMemoryAllocate {
        /// Out: RSX memory handle.
        mem_handle_ptr: u32,
        /// Out: mapped address.
        mem_addr_ptr: u32,
        /// In: allocation size.
        size: u32,
        /// In: allocation flags.
        flags: u64,
        /// In: raw arg5.
        a5: u64,
        /// In: raw arg6.
        a6: u64,
        /// In: raw arg7.
        a7: u64,
    },
    /// `sys_rsx_memory_free`.
    SysRsxMemoryFree {
        /// In: RSX memory handle.
        mem_handle: u32,
    },
    /// `sys_rsx_context_allocate`.
    SysRsxContextAllocate {
        /// Out: context id.
        context_id_ptr: u32,
        /// Out: lpar DMA control address.
        lpar_dma_control_ptr: u32,
        /// Out: lpar driver-info address.
        lpar_driver_info_ptr: u32,
        /// Out: lpar reports address.
        lpar_reports_ptr: u32,
        /// In: parent memory context.
        mem_ctx: u64,
        /// In: system mode flags.
        system_mode: u64,
    },
    /// `sys_rsx_context_free`.
    SysRsxContextFree {
        /// In: RSX context id.
        context_id: u32,
    },
    /// `sys_rsx_context_iomap`. Records the IO -> EA mapping in
    /// `SysRsxContext`. `context_id` must be `0x5555_5555`, `io` /
    /// `ea` / `size` must be non-zero and 1 MiB aligned, and `size`
    /// must fit in the backed iomap region (see
    /// `cellgov_ps3_abi::hw::address_space::PS3_RSX_IOMAP_SIZE`).
    /// libgcm_sys.prx screens the same arguments before it traps. It
    /// refuses any of the three whose low 20 bits are set. It also
    /// refuses a mapping whose end, counted in MiB, runs past the
    /// region it was told backs the iomap. It reads `context_id` back
    /// out of the context it allocated rather than spelling the value
    /// out.
    SysRsxContextIomap {
        /// In: RSX context id (must be `0x5555_5555`).
        context_id: u32,
        /// In: IO offset within the iomap region.
        io: u32,
        /// In: guest EA the IO offset maps to.
        ea: u32,
        /// In: size of the mapping in bytes.
        size: u32,
        /// In: mapping flags (unused by CellGov's model).
        flags: u64,
    },
    /// `sys_rsx_device_map`. Returns the RSX device-map address in
    /// `dev_addr` OUT (low 32 bits of an 8-byte BE u64 store);
    /// libgcm_sys.prx reads the value only when the syscall returns
    /// `CELL_OK`. `a2` OUT goes unused: libgcm_sys.prx hands it a
    /// separate zeroed stack doubleword and never reads it back.
    SysRsxDeviceMap {
        /// Out: dev_addr (8-byte BE u64; libgcm reads low 32 bits).
        dev_addr_ptr: u32,
        /// Out: unused; libgcm_sys.prx never reads it back.
        a2_ptr: u32,
        /// In: device id. Must be `8` (the only id used during boot;
        /// `cellGcmInitPerfMon` would use 7 / 9 / 10 / 11 / 12 but
        /// those paths are not modeled yet).
        dev_id: u32,
    },
    /// `package_id` selects the sub-command (FLIP_MODE, FLIP_BUFFER,
    /// SET_DISPLAY_BUFFER, SET_FLIP_HANDLER, SET_VBLANK_HANDLER, ...).
    SysRsxContextAttribute {
        /// In: RSX context id.
        context_id: u32,
        /// In: sub-command selector.
        package_id: u32,
        /// In: raw arg3.
        a3: u64,
        /// In: raw arg4.
        a4: u64,
        /// In: raw arg5.
        a5: u64,
        /// In: raw arg6.
        a6: u64,
    },
    /// `sys_ss_access_control_engine`. Three useful pkg_ids:
    /// `1` writes the caller's authority-id to `*a3` (debug/root only;
    /// user-perm returns CELL_ENOSYS). `2` writes authority-id to
    /// `*a2` for any caller. `3` is a debug/root no-op. Anything else
    /// is the SS-domain "invalid pkg_id" status.
    SsAccessControlEngine {
        /// In: subcommand selector (r3).
        pkg_id: u64,
        /// In/Out: pkg-dependent pointer; for pkg_id=2 this is the
        /// out-pointer for the 64-bit authority-id.
        a2: u64,
        /// In/Out: pkg-dependent pointer; for pkg_id=1 this is the
        /// out-pointer for the 64-bit authority-id.
        a3: u64,
    },
    /// `sc` with non-zero LEV. The PPU yields `sc` with LEV = 1 as a
    /// hypercall to the hypervisor, so only a caller that builds the
    /// request by hand produces this.
    Hypercall {
        /// In: privilege level. LEV=0 is the normal-syscall path
        /// and never produces a `Hypercall` variant.
        lev: NonZeroU8,
        /// In: r11 (syscall-number register).
        r11: u64,
        /// In: r3..=r10 arguments.
        args: [u64; 8],
    },
    /// `sc` whose `r11` is outside the LV2 syscall table.
    NoSuchSyscall {
        /// In: raw `r11` value.
        number: u64,
        /// In: raw arguments.
        args: [u64; 8],
    },
    /// Unmodeled LV2 syscall slot with raw arguments for the trace.
    Unsupported {
        /// In: syscall number.
        number: u64,
        /// In: raw arguments.
        args: [u64; 8],
    },
    /// Fired by the unresolved-import trampoline planted in
    /// unpatched GOT slots. The NID rides in r4 (`args[1]`) and
    /// names the missing import. Dispatcher surfaces a structured
    /// diagnostic and fails the unit.
    UnresolvedImport {
        /// In: NID of the unresolved import.
        nid: u32,
    },
    /// Recognised syscall whose arguments are out of ABI range;
    /// `reason` names the failing field, dispatcher routes to
    /// CELL_EINVAL.
    Malformed {
        /// In: syscall number.
        number: u64,
        /// In: failing-field description.
        reason: &'static str,
        /// In: raw arguments.
        args: [u64; 8],
    },
}

impl Lv2Request {
    /// The wait-family timeout argument in microseconds, `None` for
    /// non-wait requests.
    ///
    /// `timeout == 0` means wait forever per the PS3 ABI; a non-zero
    /// timeout expires with `CELL_ETIMEDOUT` via the runtime
    /// timer-wake queue.
    pub fn wait_timeout_usec(&self) -> Option<u64> {
        match self {
            Lv2Request::MutexLock { timeout, .. }
            | Lv2Request::SemaphoreWait { timeout, .. }
            | Lv2Request::EventQueueReceive { timeout, .. }
            | Lv2Request::EventFlagWait { timeout, .. }
            | Lv2Request::LwMutexLock { timeout, .. }
            | Lv2Request::CondWait { timeout, .. }
            | Lv2Request::LwCondQueueWait { timeout, .. } => Some(*timeout),
            _ => None,
        }
    }
}

#[cfg(test)]
#[path = "tests/types_tests.rs"]
mod tests;
