/* LV2 system call numbers for the PPU microtests.
 *
 * A microtest takes each number it puts in r11 from this header and
 * defines none of its own. The list holds one define for each system
 * call that a microtest makes.
 *
 * Each number selects one slot of the LV2 kernel's system call
 * dispatch table, which holds 1024 eight-byte entries. The comment
 * above each define gives two facts:
 *   - the LV2 name: the name cellgov_ps3_abi::lv2::syscall gives the
 *     number, else a name from the LV2 archive's name table;
 *   - the citation: the dispatch-table slot of the 4.93 kernel that the
 *     number selects.
 * The test microtest_syscall_numbers in cellgov_testkit checks each
 * define against cellgov_ps3_abi, the name table and the 4.93 census.
 *
 * The header has no dependencies.
 */

#ifndef CGOV_LV2_SYSCALLS_H
#define CGOV_LV2_SYSCALLS_H

/* sys_process_getpid [OFW-4.93 lv2_kernel a:0x8000000000363BE8] */
#define SYS_PROCESS_GETPID 1
/* sys_process_get_status [OFW-4.93 lv2_kernel a:0x8000000000363C00] */
#define SYS_PROCESS_GET_STATUS 4
/* sys_process_get_number_of_object [OFW-4.93 lv2_kernel a:0x8000000000363C40] */
#define SYS_PROCESS_GET_NUMBER_OF_OBJECT 12
/* sys_process_getppid [OFW-4.93 lv2_kernel a:0x8000000000363C70] */
#define SYS_PROCESS_GETPPID 18
/* _sys_process_spawn [OFW-4.93 lv2_kernel a:0x8000000000363C88] */
#define SYS_PROCESS_SPAWN 21
/* sys_process_get_sdk_version [OFW-4.93 lv2_kernel a:0x8000000000363CA8] */
#define SYS_PROCESS_GET_SDK_VERSION 25
/* sys_process_get_ppu_guid [OFW-4.93 lv2_kernel a:0x8000000000363CD8] */
#define SYS_PROCESS_GET_PPU_GUID 31
/* sys_ppu_thread_exit [OFW-4.93 lv2_kernel a:0x8000000000363D28] */
#define SYS_PPU_THREAD_EXIT 41
/* sys_ppu_thread_yield [OFW-4.93 lv2_kernel a:0x8000000000363D38] */
#define SYS_PPU_THREAD_YIELD 43
/* sys_ppu_thread_join [OFW-4.93 lv2_kernel a:0x8000000000363D40] */
#define SYS_PPU_THREAD_JOIN 44
/* sys_ppu_thread_set_priority [OFW-4.93 lv2_kernel a:0x8000000000363D58] */
#define SYS_PPU_THREAD_SET_PRIORITY 47
/* sys_ppu_thread_get_priority [OFW-4.93 lv2_kernel a:0x8000000000363D60] */
#define SYS_PPU_THREAD_GET_PRIORITY 48
/* sys_ppu_thread_get_stack_information [OFW-4.93 lv2_kernel a:0x8000000000363D68] */
#define SYS_PPU_THREAD_GET_STACK 49
/* _sys_ppu_thread_create [OFW-4.93 lv2_kernel a:0x8000000000363D80] */
#define SYS_PPU_THREAD_CREATE 52
/* sys_ppu_thread_start [OFW-4.93 lv2_kernel a:0x8000000000363D88] */
#define SYS_PPU_THREAD_START 53
/* sys_timer_create [OFW-4.93 lv2_kernel a:0x8000000000363E10] */
#define SYS_TIMER_CREATE 70
/* sys_timer_destroy [OFW-4.93 lv2_kernel a:0x8000000000363E18] */
#define SYS_TIMER_DESTROY 71
/* sys_event_flag_create [OFW-4.93 lv2_kernel a:0x8000000000363E70] */
#define SYS_EVENT_FLAG_CREATE 82
/* sys_event_flag_destroy [OFW-4.93 lv2_kernel a:0x8000000000363E78] */
#define SYS_EVENT_FLAG_DESTROY 83
/* sys_event_flag_wait [OFW-4.93 lv2_kernel a:0x8000000000363E88] */
#define SYS_EVENT_FLAG_WAIT 85
/* sys_event_flag_trywait [OFW-4.93 lv2_kernel a:0x8000000000363E90] */
#define SYS_EVENT_FLAG_TRYWAIT 86
/* sys_event_flag_set [OFW-4.93 lv2_kernel a:0x8000000000363E98] */
#define SYS_EVENT_FLAG_SET 87
/* sys_semaphore_create [OFW-4.93 lv2_kernel a:0x8000000000363EB0] */
#define SYS_SEMAPHORE_CREATE 90
/* sys_semaphore_destroy [OFW-4.93 lv2_kernel a:0x8000000000363EB8] */
#define SYS_SEMAPHORE_DESTROY 91
/* sys_semaphore_wait [OFW-4.93 lv2_kernel a:0x8000000000363EC0] */
#define SYS_SEMAPHORE_WAIT 92
/* sys_semaphore_trywait [OFW-4.93 lv2_kernel a:0x8000000000363EC8] */
#define SYS_SEMAPHORE_TRYWAIT 93
/* sys_semaphore_post [OFW-4.93 lv2_kernel a:0x8000000000363ED0] */
#define SYS_SEMAPHORE_POST 94
/* sys_lwmutex_create [OFW-4.93 lv2_kernel a:0x8000000000363ED8] */
#define SYS_LWMUTEX_CREATE 95
/* sys_lwmutex_destroy [OFW-4.93 lv2_kernel a:0x8000000000363EE0] */
#define SYS_LWMUTEX_DESTROY 96
/* sys_lwmutex_lock [OFW-4.93 lv2_kernel a:0x8000000000363EE8] */
#define SYS_LWMUTEX_LOCK 97
/* sys_lwmutex_unlock [OFW-4.93 lv2_kernel a:0x8000000000363EF0] */
#define SYS_LWMUTEX_UNLOCK 98
/* sys_mutex_create [OFW-4.93 lv2_kernel a:0x8000000000363F00] */
#define SYS_MUTEX_CREATE 100
/* sys_mutex_destroy [OFW-4.93 lv2_kernel a:0x8000000000363F08] */
#define SYS_MUTEX_DESTROY 101
/* sys_mutex_lock [OFW-4.93 lv2_kernel a:0x8000000000363F10] */
#define SYS_MUTEX_LOCK 102
/* sys_mutex_trylock [OFW-4.93 lv2_kernel a:0x8000000000363F18] */
#define SYS_MUTEX_TRYLOCK 103
/* sys_mutex_unlock [OFW-4.93 lv2_kernel a:0x8000000000363F20] */
#define SYS_MUTEX_UNLOCK 104
/* sys_cond_create [OFW-4.93 lv2_kernel a:0x8000000000363F28] */
#define SYS_COND_CREATE 105
/* sys_cond_destroy [OFW-4.93 lv2_kernel a:0x8000000000363F30] */
#define SYS_COND_DESTROY 106
/* sys_cond_wait [OFW-4.93 lv2_kernel a:0x8000000000363F38] */
#define SYS_COND_WAIT 107
/* sys_cond_signal [OFW-4.93 lv2_kernel a:0x8000000000363F40] */
#define SYS_COND_SIGNAL 108
/* sys_cond_signal_all [OFW-4.93 lv2_kernel a:0x8000000000363F48] */
#define SYS_COND_SIGNAL_ALL 109
/* sys_cond_signal_to [OFW-4.93 lv2_kernel a:0x8000000000363F50] */
#define SYS_COND_SIGNAL_TO 110
/* _sys_lwcond_create [OFW-4.93 lv2_kernel a:0x8000000000363F58] */
#define SYS_LWCOND_CREATE 111
/* _sys_lwcond_destroy [OFW-4.93 lv2_kernel a:0x8000000000363F60] */
#define SYS_LWCOND_DESTROY 112
/* _sys_lwcond_queue_wait [OFW-4.93 lv2_kernel a:0x8000000000363F68] */
#define SYS_LWCOND_QUEUE_WAIT 113
/* sys_semaphore_get_value [OFW-4.93 lv2_kernel a:0x8000000000363F70] */
#define SYS_SEMAPHORE_GET_VALUE 114
/* _sys_lwcond_signal [OFW-4.93 lv2_kernel a:0x8000000000363F78] */
#define SYS_LWCOND_SIGNAL 115
/* _sys_lwcond_signal_all [OFW-4.93 lv2_kernel a:0x8000000000363F80] */
#define SYS_LWCOND_SIGNAL_ALL 116
/* sys_event_flag_clear [OFW-4.93 lv2_kernel a:0x8000000000363F90] */
#define SYS_EVENT_FLAG_CLEAR 118
/* sys_rwlock_create [OFW-4.93 lv2_kernel a:0x8000000000363FA0] */
#define SYS_RWLOCK_CREATE 120
/* sys_rwlock_destroy [OFW-4.93 lv2_kernel a:0x8000000000363FA8] */
#define SYS_RWLOCK_DESTROY 121
/* sys_event_queue_create [OFW-4.93 lv2_kernel a:0x8000000000363FE0] */
#define SYS_EVENT_QUEUE_CREATE 128
/* sys_event_queue_destroy [OFW-4.93 lv2_kernel a:0x8000000000363FE8] */
#define SYS_EVENT_QUEUE_DESTROY 129
/* sys_event_queue_receive [OFW-4.93 lv2_kernel a:0x8000000000363FF0] */
#define SYS_EVENT_QUEUE_RECEIVE 130
/* sys_event_queue_tryreceive [OFW-4.93 lv2_kernel a:0x8000000000363FF8] */
#define SYS_EVENT_QUEUE_TRYRECEIVE 131
/* sys_event_flag_cancel [OFW-4.93 lv2_kernel a:0x8000000000364000] */
#define SYS_EVENT_FLAG_CANCEL 132
/* sys_event_port_create [OFW-4.93 lv2_kernel a:0x8000000000364010] */
#define SYS_EVENT_PORT_CREATE 134
/* sys_event_port_destroy [OFW-4.93 lv2_kernel a:0x8000000000364018] */
#define SYS_EVENT_PORT_DESTROY 135
/* sys_event_port_connect_local [OFW-4.93 lv2_kernel a:0x8000000000364020] */
#define SYS_EVENT_PORT_CONNECT_LOCAL 136
/* sys_event_port_disconnect [OFW-4.93 lv2_kernel a:0x8000000000364028] */
#define SYS_EVENT_PORT_DISCONNECT 137
/* sys_event_port_send [OFW-4.93 lv2_kernel a:0x8000000000364030] */
#define SYS_EVENT_PORT_SEND 138
/* sys_event_flag_get [OFW-4.93 lv2_kernel a:0x8000000000364038] */
#define SYS_EVENT_FLAG_GET 139
/* sys_event_port_connect_ipc [OFW-4.93 lv2_kernel a:0x8000000000364040] */
#define SYS_EVENT_PORT_CONNECT_IPC 140
/* sys_timer_usleep [OFW-4.93 lv2_kernel a:0x8000000000364048] */
#define SYS_TIMER_USLEEP 141
/* sys_timer_sleep [OFW-4.93 lv2_kernel a:0x8000000000364050] */
#define SYS_TIMER_SLEEP 142
/* sys_time_get_timezone [OFW-4.93 lv2_kernel a:0x8000000000364060] */
#define SYS_TIME_GET_TIMEZONE 144
/* sys_time_get_current_time [OFW-4.93 lv2_kernel a:0x8000000000364068] */
#define SYS_TIME_GET_CURRENT_TIME 145
/* sys_time_get_timebase_frequency [OFW-4.93 lv2_kernel a:0x8000000000364078] */
#define SYS_TIME_GET_TIMEBASE_FREQUENCY 147
/* sys_raw_spu_create_interrupt_tag [OFW-4.93 lv2_kernel a:0x8000000000364090] */
#define SYS_RAW_SPU_CREATE_INTERRUPT_TAG 150
/* sys_raw_spu_set_int_mask [OFW-4.93 lv2_kernel a:0x8000000000364098] */
#define SYS_RAW_SPU_SET_INT_MASK 151
/* sys_raw_spu_get_int_mask [OFW-4.93 lv2_kernel a:0x80000000003640A0] */
#define SYS_RAW_SPU_GET_INT_MASK 152
/* sys_raw_spu_set_int_stat [OFW-4.93 lv2_kernel a:0x80000000003640A8] */
#define SYS_RAW_SPU_SET_INT_STAT 153
/* sys_raw_spu_get_int_stat [OFW-4.93 lv2_kernel a:0x80000000003640B0] */
#define SYS_RAW_SPU_GET_INT_STAT 154
/* sys_spu_image_open [OFW-4.93 lv2_kernel a:0x80000000003640C0] */
#define SYS_SPU_IMAGE_OPEN 156
/* sys_spu_image_import [OFW-4.93 lv2_kernel a:0x80000000003640C8] */
#define SYS_SPU_IMAGE_IMPORT 157
/* sys_spu_image_close [OFW-4.93 lv2_kernel a:0x80000000003640D0] */
#define SYS_SPU_IMAGE_CLOSE 158
/* sys_raw_spu_create [OFW-4.93 lv2_kernel a:0x80000000003640E0] */
#define SYS_RAW_SPU_CREATE 160
/* sys_raw_spu_destroy [OFW-4.93 lv2_kernel a:0x80000000003640E8] */
#define SYS_RAW_SPU_DESTROY 161
/* sys_raw_spu_read_puint_mb [OFW-4.93 lv2_kernel a:0x80000000003640F8] */
#define SYS_RAW_SPU_READ_PUINT_MB 163
/* sys_spu_thread_get_exit_status [OFW-4.93 lv2_kernel a:0x8000000000364108] */
#define SYS_SPU_THREAD_GET_EXIT_STATUS 165
/* sys_spu_thread_set_argument [OFW-4.93 lv2_kernel a:0x8000000000364110] */
#define SYS_SPU_THREAD_SET_ARGUMENT 166
/* sys_spu_initialize [OFW-4.93 lv2_kernel a:0x8000000000364128] */
#define SYS_SPU_INITIALIZE 169
/* sys_spu_thread_group_create [OFW-4.93 lv2_kernel a:0x8000000000364130] */
#define SYS_SPU_THREAD_GROUP_CREATE 170
/* sys_spu_thread_group_destroy [OFW-4.93 lv2_kernel a:0x8000000000364138] */
#define SYS_SPU_THREAD_GROUP_DESTROY 171
/* sys_spu_thread_group_start [OFW-4.93 lv2_kernel a:0x8000000000364148] */
#define SYS_SPU_THREAD_GROUP_START 173
/* sys_spu_thread_group_suspend [OFW-4.93 lv2_kernel a:0x8000000000364150] */
#define SYS_SPU_THREAD_GROUP_SUSPEND 174
/* sys_spu_thread_group_resume [OFW-4.93 lv2_kernel a:0x8000000000364158] */
#define SYS_SPU_THREAD_GROUP_RESUME 175
/* sys_spu_thread_group_yield [OFW-4.93 lv2_kernel a:0x8000000000364160] */
#define SYS_SPU_THREAD_GROUP_YIELD 176
/* sys_spu_thread_group_terminate [OFW-4.93 lv2_kernel a:0x8000000000364168] */
#define SYS_SPU_THREAD_GROUP_TERMINATE 177
/* sys_spu_thread_group_join [OFW-4.93 lv2_kernel a:0x8000000000364170] */
#define SYS_SPU_THREAD_GROUP_JOIN 178
/* sys_spu_thread_group_set_priority [OFW-4.93 lv2_kernel a:0x8000000000364178] */
#define SYS_SPU_THREAD_GROUP_SET_PRIORITY 179
/* sys_spu_thread_group_get_priority [OFW-4.93 lv2_kernel a:0x8000000000364180] */
#define SYS_SPU_THREAD_GROUP_GET_PRIORITY 180
/* sys_spu_thread_write_ls [OFW-4.93 lv2_kernel a:0x8000000000364188] */
#define SYS_SPU_THREAD_WRITE_LS 181
/* sys_spu_thread_read_ls [OFW-4.93 lv2_kernel a:0x8000000000364190] */
#define SYS_SPU_THREAD_READ_LS 182
/* sys_spu_thread_write_snr [OFW-4.93 lv2_kernel a:0x80000000003641A0] */
#define SYS_SPU_THREAD_WRITE_SNR 184
/* sys_spu_thread_set_spu_cfg [OFW-4.93 lv2_kernel a:0x80000000003641B8] */
#define SYS_SPU_THREAD_SET_SPU_CFG 187
/* sys_spu_thread_get_spu_cfg [OFW-4.93 lv2_kernel a:0x80000000003641C0] */
#define SYS_SPU_THREAD_GET_SPU_CFG 188
/* sys_spu_thread_write_ls_mb [OFW-4.93 lv2_kernel a:0x80000000003641D0] */
#define SYS_SPU_THREAD_WRITE_SPU_MB 190
/* sys_raw_spu_set_spu_cfg [OFW-4.93 lv2_kernel a:0x8000000000364200] */
#define SYS_RAW_SPU_SET_SPU_CFG 196
/* sys_raw_spu_get_spu_cfg [OFW-4.93 lv2_kernel a:0x8000000000364208] */
#define SYS_RAW_SPU_GET_SPU_CFG 197
/* sys_raw_spu_recover_page_fault [OFW-4.93 lv2_kernel a:0x8000000000364218] */
#define SYS_RAW_SPU_RECOVER_PAGE_FAULT 199
/* sys_memory_container_create [OFW-4.93 lv2_kernel a:0x8000000000364600] */
#define SYS_MEMORY_CONTAINER_CREATE_OLD 324
/* sys_mmapper_free_shared_memory [OFW-4.93 lv2_kernel a:0x8000000000364628] */
#define SYS_MMAPPER_FREE_SHM 329
/* sys_mmapper_allocate_address [OFW-4.93 lv2_kernel a:0x8000000000364630] */
#define SYS_MMAPPER_ALLOCATE_ADDRESS 330
/* sys_mmapper_free_address [OFW-4.93 lv2_kernel a:0x8000000000364638] */
#define SYS_MMAPPER_FREE_ADDRESS 331
/* sys_mmapper_allocate_shared_memory [OFW-4.93 lv2_kernel a:0x8000000000364640] */
#define SYS_MMAPPER_ALLOCATE_SHM 332
/* sys_mmapper_map_shared_memory [OFW-4.93 lv2_kernel a:0x8000000000364650] */
#define SYS_MMAPPER_MAP_SHM 334
/* sys_mmapper_unmap_shared_memory [OFW-4.93 lv2_kernel a:0x8000000000364658] */
#define SYS_MMAPPER_UNMAP_SHM 335
/* sys_mmapper_search_and_map [OFW-4.93 lv2_kernel a:0x8000000000364668] */
#define SYS_MMAPPER_SEARCH_AND_MAP 337
/* sys_mmapper_allocate_shared_memory_ext [OFW-4.93 lv2_kernel a:0x8000000000364678] */
#define SYS_MMAPPER_ALLOCATE_SHM_EXT 339
/* sys_memory_container_create [OFW-4.93 lv2_kernel a:0x8000000000364688] */
#define SYS_MEMORY_CONTAINER_CREATE 341
/* sys_memory_container_destroy [OFW-4.93 lv2_kernel a:0x8000000000364690] */
#define SYS_MEMORY_CONTAINER_DESTROY 342
/* sys_memory_allocate [OFW-4.93 lv2_kernel a:0x80000000003646C0] */
#define SYS_MEMORY_ALLOCATE 348
/* sys_memory_free [OFW-4.93 lv2_kernel a:0x80000000003646C8] */
#define SYS_MEMORY_FREE 349
/* sys_memory_allocate_from_container [OFW-4.93 lv2_kernel a:0x80000000003646D0] */
#define SYS_MEMORY_ALLOCATE_FROM_CONTAINER 350
/* sys_memory_get_page_attribute [OFW-4.93 lv2_kernel a:0x80000000003646D8] */
#define SYS_MEMORY_GET_PAGE_ATTRIBUTE 351
/* sys_memory_get_user_memory_size [OFW-4.93 lv2_kernel a:0x80000000003646E0] */
#define SYS_MEMORY_GET_USER_MEMORY_SIZE 352
/* sys_mmapper_allocate_shared_memory_from_container [OFW-4.93 lv2_kernel a:0x8000000000364730] */
#define SYS_MMAPPER_ALLOCATE_SHM_FROM_CT 362
/* sys_uart_get_params [OFW-4.93 lv2_kernel a:0x8000000000364770] */
#define SYS_UART_GET_PARAMS 370
/* sys_tty_write [OFW-4.93 lv2_kernel a:0x8000000000364878] */
#define SYS_TTY_WRITE 403
/* unnamed [OFW-4.93 lv2_kernel a:0x8000000000364A50] */
#define SYS_UNOWNED_462 462
/* _sys_prx_load_module [OFW-4.93 lv2_kernel a:0x8000000000364AE0] */
#define SYS_PRX_LOAD_MODULE 480
/* _sys_prx_start_module [OFW-4.93 lv2_kernel a:0x8000000000364AE8] */
#define SYS_PRX_START_MODULE 481
/* _sys_prx_stop_module [OFW-4.93 lv2_kernel a:0x8000000000364AF0] */
#define SYS_PRX_STOP_MODULE 482
/* _sys_prx_unload_module [OFW-4.93 lv2_kernel a:0x8000000000364AF8] */
#define SYS_PRX_UNLOAD_MODULE 483
/* _sys_prx_register_module [OFW-4.93 lv2_kernel a:0x8000000000364B00] */
#define SYS_PRX_REGISTER_MODULE 484
/* _sys_prx_get_module_list [OFW-4.93 lv2_kernel a:0x8000000000364B50] */
#define SYS_PRX_GET_MODULE_LIST 494
/* _sys_prx_get_module_id_by_name [OFW-4.93 lv2_kernel a:0x8000000000364B60] */
#define SYS_PRX_GET_MODULE_ID_BY_NAME 496
/* sys_hid_manager_is_process_permission_root [OFW-4.93 lv2_kernel a:0x8000000000364BE0] */
#define SYS_HID_IS_ROOT 512
/* sys_config_open [OFW-4.93 lv2_kernel a:0x8000000000364C00] */
#define SYS_CONFIG_OPEN 516
/* sys_config_close [OFW-4.93 lv2_kernel a:0x8000000000364C08] */
#define SYS_CONFIG_CLOSE 517
/* sys_config_get_service_event [OFW-4.93 lv2_kernel a:0x8000000000364C10] */
#define SYS_CONFIG_GET_EVENT 518
/* sys_config_add_service_listener [OFW-4.93 lv2_kernel a:0x8000000000364C18] */
#define SYS_CONFIG_ADD_LISTENER 519
/* sys_config_remove_service_listener [OFW-4.93 lv2_kernel a:0x8000000000364C20] */
#define SYS_CONFIG_REMOVE_LISTENER 520
/* sys_config_register_service [OFW-4.93 lv2_kernel a:0x8000000000364C28] */
#define SYS_CONFIG_REGISTER_SERVICE 521
/* sys_config_unregister_service [OFW-4.93 lv2_kernel a:0x8000000000364C30] */
#define SYS_CONFIG_UNREGISTER_SERVICE 522
/* sys_usbd_initialize [OFW-4.93 lv2_kernel a:0x8000000000364C70] */
#define SYS_USBD_INITIALIZE 530
/* sys_usbd_finalize [OFW-4.93 lv2_kernel a:0x8000000000364C78] */
#define SYS_USBD_FINALIZE 531
/* sys_usbd_get_device_list [OFW-4.93 lv2_kernel a:0x8000000000364C80] */
#define SYS_USBD_GET_DEVICE_LIST 532
/* sys_usbd_unregister_ldd [OFW-4.93 lv2_kernel a:0x8000000000364CA0] */
#define SYS_USBD_UNREGISTER_LDD 536
/* sys_usbd_detect_event [OFW-4.93 lv2_kernel a:0x8000000000364CC8] */
#define SYS_USBD_DETECT_EVENT 541
/* sys_rsx_memory_allocate [OFW-4.93 lv2_kernel a:0x80000000003650C0] */
#define SYS_RSX_MEMORY_ALLOCATE 668
/* sys_rsx_memory_free [OFW-4.93 lv2_kernel a:0x80000000003650C8] */
#define SYS_RSX_MEMORY_FREE 669
/* sys_rsx_context_free [OFW-4.93 lv2_kernel a:0x80000000003650D8] */
#define SYS_RSX_CONTEXT_FREE 671
/* sys_rsx_context_iomap [OFW-4.93 lv2_kernel a:0x80000000003650E0] */
#define SYS_RSX_CONTEXT_IOMAP 672
/* sys_rsx_context_attribute [OFW-4.93 lv2_kernel a:0x80000000003650F0] */
#define SYS_RSX_CONTEXT_ATTRIBUTE 674
/* sys_rsx_attribute [OFW-4.93 lv2_kernel a:0x8000000000365108] */
#define SYS_RSX_ATTRIBUTE 677
/* sys_fs_open [OFW-4.93 lv2_kernel a:0x80000000003654E8] */
#define SYS_FS_OPEN 801
/* sys_fs_read [OFW-4.93 lv2_kernel a:0x80000000003654F0] */
#define SYS_FS_READ 802
/* sys_fs_write [OFW-4.93 lv2_kernel a:0x80000000003654F8] */
#define SYS_FS_WRITE 803
/* sys_fs_close [OFW-4.93 lv2_kernel a:0x8000000000365500] */
#define SYS_FS_CLOSE 804
/* sys_fs_opendir [OFW-4.93 lv2_kernel a:0x8000000000365508] */
#define SYS_FS_OPENDIR 805
/* sys_fs_readdir [OFW-4.93 lv2_kernel a:0x8000000000365510] */
#define SYS_FS_READDIR 806
/* sys_fs_closedir [OFW-4.93 lv2_kernel a:0x8000000000365518] */
#define SYS_FS_CLOSEDIR 807
/* sys_fs_stat [OFW-4.93 lv2_kernel a:0x8000000000365520] */
#define SYS_FS_STAT 808
/* sys_fs_fstat [OFW-4.93 lv2_kernel a:0x8000000000365528] */
#define SYS_FS_FSTAT 809
/* sys_fs_mkdir [OFW-4.93 lv2_kernel a:0x8000000000365538] */
#define SYS_FS_MKDIR 811
/* sys_fs_rename [OFW-4.93 lv2_kernel a:0x8000000000365540] */
#define SYS_FS_RENAME 812
/* sys_fs_rmdir [OFW-4.93 lv2_kernel a:0x8000000000365548] */
#define SYS_FS_RMDIR 813
/* sys_fs_unlink [OFW-4.93 lv2_kernel a:0x8000000000365550] */
#define SYS_FS_UNLINK 814
/* sys_fs_lseek [OFW-4.93 lv2_kernel a:0x8000000000365570] */
#define SYS_FS_LSEEK 818
/* sys_fs_chmod [OFW-4.93 lv2_kernel a:0x80000000003655F0] */
#define SYS_FS_CHMOD 834
/* sys_ss_update_manager [OFW-4.93 lv2_kernel a:0x80000000003656D8] */
#define SYS_SS_UPDATE_MANAGER 863
/* sys_ss_access_control_engine [OFW-4.93 lv2_kernel a:0x8000000000365718] */
#define SYS_SS_ACCESS_CONTROL 871
/* sys_ss_get_open_psid [OFW-4.93 lv2_kernel a:0x8000000000365720] */
#define SYS_SS_GET_OPEN_PSID 872
/* sys_ss_get_cache_of_product_mode [OFW-4.93 lv2_kernel a:0x8000000000365728] */
#define SYS_SS_GET_CACHE_OF_PRODUCT_MODE 873

#endif /* CGOV_LV2_SYSCALLS_H */
