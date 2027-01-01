use std::num::NonZeroU8;

/// LV2 syscall request from a PPU `sc` instruction.
///
/// The fidelity map in [`crate::request::fidelity`] covers every [`Lv2RequestKind`].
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
    /// Registers an SPU ELF in [`crate::image::ContentStore`] under a synthetic path.
    /// `handle_out` points to the image structure that receives the handle.
    SpuImageImport {
        /// Out: SPU image struct pointer (16 bytes, BE).
        handle_out: u32,
        /// In: raw SPU ELF bytes pointer.
        img_ptr: u32,
        /// In: SPU ELF length in bytes.
        /// Classification keeps the full `size_t`. The dispatcher refuses zero and sets no
        /// upper limit of its own.
        size: u64,
        /// In: image type tag. The synthetic path includes this tag.
        type_id: u32,
    },
    /// `sys_spu_thread_group_create`.
    SpuThreadGroupCreate {
        /// Out: group id.
        id_ptr: u32,
        /// In: thread count.
        num_threads: u32,
        /// In: group priority. The classifier requires sign extension of the signed `int`.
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
    /// `sys_spu_thread_group_destroy` refuses a running group with `CELL_EBUSY`.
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
    /// `sys_spu_thread_group_terminate`.
    SpuThreadGroupTerminate {
        /// In: group id.
        group_id: u32,
        /// In: termination status.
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
        /// In: local-store address from the low 32 bits of the argument.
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
        /// In: local-store address from the low 32 bits of the argument.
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
    /// Reports the current time with a nanosecond component in `0..=999_999_999`.
    TimeGetCurrentTime {
        /// Out: seconds.
        sec_ptr: u32,
        /// Out: nanoseconds.
        nsec_ptr: u32,
    },
    /// `sys_time_get_timebase_frequency`.
    TimeGetTimebaseFrequency,
    /// CellGov writes zero to both outputs for UTC without daylight saving.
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
        /// In: configuration bits for OR mode. A set bit selects OR mode for its register.
        ///
        /// - Bit 0 controls signal-notification register 1.
        /// - Bit 1 controls signal-notification register 2.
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
        /// In: port mask. Bit `n` requests port `n`.
        /// The dispatcher selects the lowest free requested port.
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
    /// `sys_mutex_lock`. See [`Lv2Request::wait_timeout_usec`] for timeout semantics.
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
    /// `sys_semaphore_wait`. See [`Lv2Request::wait_timeout_usec`] for timeout semantics.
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
        /// In: destroy mode. `SYS_EVENT_QUEUE_DESTROY_FORCE` allows destruction when receivers are parked.
        mode: u32,
    },
    /// On success, the syscall returns the event source and three data words in `r4..=r7`.
    /// See [`Lv2Request::wait_timeout_usec`] for timeout semantics.
    EventQueueReceive {
        /// In: queue id.
        queue_id: u32,
        /// In: event pointer. CellGov does not write through it.
        /// CellGov includes it in the pending-response hash.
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
        /// In: receive mode for a nonempty request.
        ///
        /// - `0` returns the bytes already queued.
        /// - `1` waits until at least one byte is available.
        ///
        /// The byte count can be less than `size` in either mode.
        mode: u32,
    },
    /// `sys_uart_send`: writes PS3AV command packets to the UART.
    UartSend {
        /// In: packet buffer.
        buf_ptr: u32,
        /// In: buffer size in bytes.
        size: u64,
        /// In: send mode.
        ///
        /// - `0` requests a chunked nonblocking send.
        /// - `1` requests a blocking send. CellGov handles it without parking.
        /// - `2` requests a whole-buffer nonblocking send.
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
    /// `sys_usbd_open_pipe`. CellGov does not decode its three unknown middle arguments or its
    /// trailing attributes.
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
    /// Sends an event through the port's bound queue.
    ///
    /// # Errors
    ///
    /// - `CELL_ESRCH` if the port is unknown.
    /// - `CELL_ESRCH` if the bound queue no longer exists.
    /// - `CELL_ENOTCONN` if the port has no binding.
    /// - `CELL_EBUSY` if the queue is full.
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
    /// `sys_event_flag_wait`. See [`Lv2Request::wait_timeout_usec`] for timeout semantics.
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
    /// Cancels event flag waiters. A null `num_ptr` discards the count.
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
    /// Allocates guest memory with the page size selected by `flags`.
    ///
    /// - `0x400` selects 1 MiB pages.
    /// - `0x200` selects 64 KiB pages.
    /// - `0` selects the default 1 MiB pages.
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
        /// In: signed exit status. The classifier accepts sign-extended `int32_t` values.
        code: i32,
    },
    /// Starts a child process from the path named by `argv[0]`.
    /// The block at `block_ptr` starts with a 64-bit offset to the pointer table.
    /// The dispatcher requires a null pointer after the `argv` entries within `block_size`.
    ///
    /// Facts: `topic:lv2.process_spawn_wrappers`.
    ProcessSpawn {
        /// Out: child pid.
        pid_out_ptr: u32,
        /// In: signed primary thread priority. Classification requires sign extension.
        prio: i32,
        /// In: raw spawn flags. Dispatch reports nonzero flags without applying them.
        flags: u64,
        /// In: marshalled block pointer.
        block_ptr: u32,
        /// In: marshalled block size in bytes.
        block_size: u32,
        /// In: adapter data word (sc 27 r8), 0 when absent (sc 21
        /// has no data-word slot; its r8 rides in `unconsumed`).
        data_word: u64,
        /// In: trailing registers. The dispatcher logs their values if either is nonzero.
        /// The dispatcher does not use them to start the child.
        ///
        /// - Syscall 21 stores `r8` and `r9` here.
        /// - Syscall 27 stores `r9` and `r10` here.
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
        /// In: raw r6. Dispatch reports nonzero values without applying them.
        ///
        /// Facts: `lv2.process.exit2_wrapper_r6`, `lv2.process.exitspawn_word`.
        arg4: u64,
    },
    /// `sys_process_get_status` returns the process status as the syscall result.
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
    /// Checks whether the address is in a tracked PPU thread's stack.
    /// The separate sysPrxForUser NID handler checks the region directly.
    ProcessIsStack {
        /// In: address to query.
        addr: u32,
    },
    /// Checks whether the addressed region permits an SPU lock-line reservation.
    /// The requested SPU types in `flags` also affect the result.
    ProcessIsSpuLockLineReservationAddress {
        /// In: address to query.
        addr: u32,
        /// In: reservation flags.
        flags: u64,
    },
    /// `sys_spu_initialize` reserves part of the process SPU pool for Raw SPUs.
    /// The rest of the pool serves managed SPU threads.
    SpuInitialize {
        /// In: maximum number of usable SPUs. CellGov ignores this argument and uses the fixed process pool size.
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
        /// In: the wake protocol. This word is a value and no pointer.
        attr_ptr: u32,
    },
    /// `sys_lwmutex_destroy`.
    LwMutexDestroy {
        /// In: lwmutex id.
        id: u32,
    },
    /// Locks an lwmutex. The HLE wrapper supplies `mutex_ptr` so the wake handler
    /// can update the user-space mutex. See [`Lv2Request::wait_timeout_usec`] for timeout semantics.
    LwMutexLock {
        /// In: lwmutex id.
        id: u32,
        /// In: user-space `sys_lwmutex_t` address. The raw syscall uses zero and skips the user-space update.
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
    /// Reads from the current file offset and advances it by the number of bytes read.
    /// On success, the syscall writes the byte count to `nread_out_ptr` and returns zero.
    FsRead {
        /// In: fd.
        fd: u32,
        /// Out: read buffer.
        buf_ptr: u32,
        /// In: requested byte count.
        nbytes: u64,
        /// Out: 64-bit byte count at an 8-byte-aligned address.
        nread_out_ptr: u32,
    },
    /// Selects a file offset using `whence`.
    ///
    /// - `0` selects `SEEK_SET`.
    /// - `1` selects `SEEK_CUR`.
    /// - `2` selects `SEEK_END`.
    ///
    /// Other values return `CELL_EINVAL`.
    FsLseek {
        /// In: fd.
        fd: u32,
        /// In: signed offset.
        offset: i64,
        /// In: whence selector.
        whence: u32,
        /// Out: 64-bit position at an 8-byte-aligned address.
        pos_out_ptr: u32,
    },
    /// `stat_out_ptr` receives a 56-byte `CellFsStat`, 8-byte aligned.
    FsFstat {
        /// In: fd.
        fd: u32,
        /// Out: CellFsStat buffer.
        stat_out_ptr: u32,
    },
    /// Reads file status by path. See [`Self::FsFstat`] for the output layout.
    FsStat {
        /// In: path string pointer.
        path_ptr: u32,
        /// Out: CellFsStat buffer.
        stat_out_ptr: u32,
    },
    /// `sys_fs_opendir` snapshots the directory. CellGov sorts entries after
    /// `.` and `..` by UTF-8 bytes.
    ///
    /// Facts: `lv2.fs.directory_entry_order`.
    FsOpendir {
        /// In: path string pointer (NUL-terminated guest UTF-8).
        path_ptr: u32,
        /// Out: u32 directory fd, 4-byte aligned.
        fd_out_ptr: u32,
    },
    /// `sys_fs_readdir` reads the next directory entry from the snapshot.
    /// On success, the syscall writes 258 to `nread_out_ptr` for an entry or zero at the end.
    FsReaddir {
        /// In: directory fd.
        fd: u32,
        /// Out: CellFsDirent buffer (258 bytes, no required alignment).
        dirent_out_ptr: u32,
        /// Out: u64 byte count, 8-byte aligned.
        nread_out_ptr: u32,
    },
    /// `sys_fs_closedir`.
    FsClosedir {
        /// In: directory fd to close.
        fd: u32,
    },
    /// `sys_fs_write`. The FS model is read-only, so a nonzero write returns `CELL_EBADF`.
    /// The syscall writes a zero count once `nwrite_ptr` passes validation.
    /// See `dispatch_fs_write` for errors and their precedence.
    FsWrite {
        /// In: fd.
        fd: u32,
        /// In: buffer pointer.
        buf_ptr: u32,
        /// In: byte count. Classification preserves all 64 bits.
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
    /// `sys_cond_wait`. See [`Lv2Request::wait_timeout_usec`] for timeout semantics.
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
    /// `_sys_lwcond_queue_wait`. See [`Lv2Request::wait_timeout_usec`] for timeout semantics.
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
    /// `_sys_ppu_thread_create`.
    PpuThreadCreate {
        /// Out: thread id.
        id_ptr: u32,
        /// In: `ppu_thread_param_t` pointer.
        /// The layout stores a 32-bit entry OPD pointer and a 32-bit TLS value.
        /// The entry OPD stores the entry address and TOC in two 32-bit words.
        param_ptr: u32,
        /// In: thread argument.
        arg: u64,
        /// In: reserved fourth argument. Dispatch reports a nonzero value.
        ///
        /// Facts: `lv2.ppu_thread.create_wrapper_r6`.
        unk: u64,
        /// In: priority. The classifier requires sign extension of the signed `int`.
        priority: i32,
        /// In: stack size in bytes.
        stacksize: u64,
        /// In: creation flags.
        flags: u64,
        /// In: NUL-terminated thread name pointer. The dispatcher does not read the name.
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
    /// Maps an I/O range to an effective address for `sys_rsx_context_iomap`.
    /// The host validates this request in `dispatch_sys_rsx_context_iomap`.
    ///
    /// Facts: `topic:lv2.rsx_iomap_wrapper`.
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
    /// Writes the RSX device map address as a big-endian `u64` for device 8.
    ///
    /// Facts: `topic:lv2.rsx_device_map_wrapper`.
    SysRsxDeviceMap {
        /// Out: address of the big-endian `u64` result.
        dev_addr_ptr: u32,
        /// Out: unused by the host.
        a2_ptr: u32,
        /// In: device id. The host supports id 8.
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
    /// `*a2` for any caller. `3` takes a process id in `a2` (debug/root
    /// only). Anything else is the SS-domain "invalid pkg_id" status.
    ///
    /// Facts: `syscall:871`.
    SsAccessControlEngine {
        /// In: subcommand selector (r3).
        pkg_id: u64,
        /// In: for pkg_id=2, the out-pointer for the 64-bit
        /// authority-id; for pkg_id=3, a process id.
        a2: u64,
        /// In: for pkg_id=1, the out-pointer for the 64-bit
        /// authority-id.
        a3: u64,
    },
    /// Represents a request with nonzero `LEV`.
    /// The PPU sends `LEV = 1` to the hypervisor.
    Hypercall {
        /// In: `LEV` from the instruction.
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
    /// Reports a missing import from the unresolved-import trampoline.
    /// The dispatcher records a diagnostic and fails the unit.
    UnresolvedImport {
        /// In: missing import's NID from `r4` (`args[1]`).
        nid: u32,
    },
    /// Reports a known syscall with an argument outside the ABI range.
    /// The dispatcher returns `CELL_EINVAL`.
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
    /// Returns the raw wait timeout in microseconds, or `None` for requests without a timeout.
    ///
    /// A zero timeout waits indefinitely. The runtime returns `CELL_ETIMEDOUT` when
    /// a nonzero timeout expires.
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
