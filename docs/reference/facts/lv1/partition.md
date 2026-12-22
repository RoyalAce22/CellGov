# The partition hypercalls

The facts of the partition hypercalls of `cellgov_lv1`: the repository,
the logical console, the DABR, the real-time clock, the partition
shutdown, and the logical PPE and partition ids. They come from the
decrypted 4.93 `lv1.self` and 4.93 LV2 kernel, read with
`cellgov dev disasm`, from captures of the reference console, from
Linux, from psdevwiki and from the PowerPC and Cell documents. The ABI
facts are in the `partition`, `repository`, `console`,
`console_try_flush`, `ppe`, `dabr` and `rtc` modules of
`cellgov_ps3_abi::lv1`. One section covers one hypercall or
one handler path. [../README.md](../README.md) gives the form of a page.

## `get_logical_partition_id`

| Fact | Citation |
| --- | --- |
| The handler writes only the return slot of r4. | [OFW-4.93 lv1 a:0x2EBDA8-0x2EBDC4] |

## `comm_dev_logical_console_construct`

| Fact | Citation |
| --- | --- |
| With the console gate off, the handler of hypercall 105 puts 0 in r3 for any input and does nothing else. | [OFW-4.93 lv1 a:0x312800-0x312814] |

## `comm_dev_logical_console_send`

| Fact | Citation |
| --- | --- |
| With the console gate off, the handler of hypercall 107 puts 0 in r3 and the count from r4 in r4 for any count, and moves no byte. | [OFW-4.93 lv1 a:0x312FA8-0x312FB4] |

## `comm_dev_logical_console_flush`

| Fact | Citation |
| --- | --- |
| With the console gate off, the handler of hypercall 109 puts 0 in r3 for any console id and does nothing else. | [OFW-4.93 lv1 a:0x313314-0x313320] |

## `shutdown_logical_partition`

| Fact | Citation |
| --- | --- |
| The handler passes the command in r3 to the partition's state change. | [OFW-4.93 lv1 a:0x2EBF5C-0x2EC080] |
| For a running partition, state 0, the state change keeps the command and does not check it. | [OFW-4.93 lv1 a:0x2CBCBC-0x2CBF68] |
| For a partition in state 0, the state change moves the partition to an ending state. | [OFW-4.93 lv1 a:0x2CBCBC-0x2CBF68] |
| For a partition in state 0, the state change tells each listener of the partition. | [OFW-4.93 lv1 a:0x2CBCBC-0x2CBF68] |
| For a partition in state 0, the state change returns 0. | [OFW-4.93 lv1 a:0x2CBCBC-0x2CBF68] |
| The handler returns `LV1_SUCCESS` unless the state change returns 5. | [OFW-4.93 lv1 a:0x2EBF5C-0x2EC080] |

## `comm_dev_logical_console_destruct`

| Fact | Citation |
| --- | --- |
| Hypercall 106 reaches lv1's memory call thunk. | [OFW-4.93 lv1 a:0x2C89CC] |
| The console family's array gives 106 its descriptor. | [OFW-4.93 lv1 a:0x363990-0x36399F] |
| The descriptor names the worker. | [OFW-4.93 lv1 a:0x350D48] |
| The worker reads the console id from the thunk's frame, then reads the gate byte. | [OFW-4.93 lv1 a:0x312FE8-0x313010] |
| The TOC slot holds the address of the gate byte. | [OFW-4.93 lv1 a:0x359C48] |
| With the gate at 1, the worker destructs the console and puts that status in r3. | [OFW-4.93 lv1 a:0x3123D8] [OFW-4.93 lv1 a:0x313040-0x31304C] |
| With the gate at 2, the worker puts 0 in r3 and does nothing else. | [OFW-4.93 lv1 a:0x313070-0x313090] |
| For any other gate value, the worker looks up the name in the TOC slot. | [OFW-4.93 lv1 a:0x359C50] |
| The name is `sys.dbgcard.dgbe`. | [OFW-4.93 lv1 a:0x326F20] |
| When the lookup leaves its out word at 6, the worker sets the gate to 2 and takes the path of gate 2. | [OFW-4.93 lv1 a:0x313014-0x31306C] |
| For any other out word, the worker sets the gate to 1 and takes the path of gate 1. | [OFW-4.93 lv1 a:0x313014-0x31306C] |

## The console call workers

| Fact | Citation |
| --- | --- |
| The console family's array gives 105 its descriptor, and the descriptor names the worker. | [OFW-4.93 lv1 a:0x363980-0x36398F] [OFW-4.93 lv1 a:0x350C88-0x350C8F] |
| The console family's array gives 107 its descriptor, and the descriptor names the worker. | [OFW-4.93 lv1 a:0x3639A0-0x3639AF] [OFW-4.93 lv1 a:0x350D30-0x350D37] |
| The console family's array gives 109 its descriptor, and the descriptor names the worker. | [OFW-4.93 lv1 a:0x3639C0-0x3639CF] [OFW-4.93 lv1 a:0x350D90-0x350D97] |
| The 105 worker reads the gate byte through the TOC slot of the 106 worker. | [OFW-4.93 lv1 a:0x312720-0x312778] |
| The 107 worker reads the gate byte through the TOC slot of the 106 worker. | [OFW-4.93 lv1 a:0x312EF0-0x312F30] |
| The 109 worker reads the gate byte through the TOC slot of the 106 worker. | [OFW-4.93 lv1 a:0x313288-0x3132B0] |

## The memory call thunk

| Fact | Citation |
| --- | --- |
| The thunk copies r4 to r10 from its frame. | [OFW-4.93 lv1 a:0x2C8B14-0x2C8B34] |

## `comm_dev_logical_console_try_flush`

| Fact | Citation |
| --- | --- |
| The console family's array gives 231 its descriptor. | [OFW-4.93 lv1 a:0x3639D0-0x3639DF] |
| The descriptor names the worker. | [OFW-4.93 lv1 a:0x350D78-0x350D7F] |
| The descriptor names the TOC of the 106 worker. | [OFW-4.93 lv1 a:0x350D80-0x350D87] |
| The worker reads the console gate byte that the 106 worker reads. | [OFW-4.93 lv1 a:0x3131CC-0x3131F4] |
| With the gate at 2, the worker puts 0 in r3 and does nothing else. | [OFW-4.93 lv1 a:0x313258-0x313264] |
| With the gate at 1, the worker calls the console flush with the flag 0 and puts that status in r3. | [OFW-4.93 lv1 a:0x313224-0x31322C] |
| The 109 worker is the same code, and passes the flag 1 to the console flush. | [OFW-4.93 lv1 a:0x3132E0-0x3132E8] |

## The logical partition ids

| Fact | Citation |
| --- | --- |
| The system manager enables the network control interface for LPAR 2 while GameOS boots. It sets the bit whose position is the LPAR id. | [PS3DEVWIKI-HV-RE s:Enabling_WLAN_Gelic_On_FAT] |
| The repository dump holds the `ss.laid` node with LPAR 2 as its third key word. | [PS3DEVWIKI-REPO s:3.41_GameOS] |

## `read_repository_node`

| Fact | Citation |
| --- | --- |
| lv1's lookup returns `NO_NODE_R3` when the walk finds no node of the key. | [OFW-4.93 lv1 a:0x2E3D38-0x2E3D40] [OFW-4.93 lv1 a:0x2E3E9C-0x2E3EB8] |
| The handler clears the two values before the lookup, and returns `NO_NODE_R3` with the cleared values in r4 and r5. | [OFW-4.93 lv1 a:0x2E52E0-0x2E5300] [OFW-4.93 lv1 a:0x2E53A4-0x2E53B8] |

## The 4.93 kernel's bus searches

| Fact | Citation |
| --- | --- |
| The storage bus search reads `bus.<n>.id` and then `bus.<n>.type` for n = 0 to 9, and stops at the first bus of type 5. | [OFW-4.93 lv2_kernel a:0x80000000002871e4-0x8000000000287228] |
| The storage bus search keeps v1 of the id. | [OFW-4.93 lv2_kernel a:0x8000000000287254-0x800000000028725c] |
| The accessor of the storage bus search gives a slot of its own frame for v2, and frees the frame without a load of that slot. | [OFW-4.93 lv2_kernel a:0x80000000000962f8-0x800000000009631c] |
| The bus search reads `bus.<n>.type` for n = 0 to 3, and stops at the first bus of type 4. | [OFW-4.93 lv2_kernel a:0x80000000002777f8-0x8000000000277830] |
| The caller of the bus search asks for type 4. | [OFW-4.93 lv2_kernel a:0x8000000000277910] |
| On the reference console, bus 1 is the first bus of type 4. | `BUS_CAPTURE` |
| On the reference console, bus 4 is the first bus of type 5. | `BUS_CAPTURE` `STORAGE_BUS_CAPTURE` |
| The bus search reads `bus.<n>.id` for the bus that it finds. | [OFW-4.93 lv2_kernel a:0x800000000027786c] |
| The kernel reads `bus.1.id` again, and keeps the low word of v2 when v2 is not 0. | [OFW-4.93 lv2_kernel a:0x8000000000093900-0x8000000000093924] |
| The bus search reads `bus.<n>.num_dev`. | [OFW-4.93 lv2_kernel a:0x8000000000277880] |
| The device loop runs as many times as `num_dev` gives. | [OFW-4.93 lv2_kernel a:0x80000000000937bc-0x80000000000937f8] |

## The 4.93 kernel's device handlers

| Fact | Citation |
| --- | --- |
| The kernel reads `bus.1.dev.<n>.type` for each device of the bus, and selects a handler for the types 3, 4 and 6. | [OFW-4.93 lv2_kernel a:0x80000000000937fc-0x8000000000093844] |
| The handler of a device of type 3 reads `bus.1.dev.<n>.id` and gives it to the device object with the bus id. | [OFW-4.93 lv2_kernel a:0x80000000000936cc-0x80000000000936ec] |
| The handler of type 3 reads `bus.1.dev.0.intr.0` after its open of the device. | [OFW-4.93 lv2_kernel a:0x8000000000093738-0x8000000000093748] |
| When v1 of that node is 2, the handler of type 3 keeps v2 in the device object. | [OFW-4.93 lv2_kernel a:0x8000000000093754-0x8000000000093790] |
| The handler of the bus's first device of type 4 reads `bus.1.dev.1.id` and gives it to the device object. | [OFW-4.93 lv2_kernel a:0x8000000000093648-0x8000000000093664] |
| The handler of type 4 reads the interrupt nodes of its device until a read fails. It keeps v2 at +128 of the device object for an interrupt of type 3, and at +136 for type 4. | [OFW-4.93 lv2_kernel a:0x800000000009356c-0x80000000000935d4] [OFW-4.93 lv2_kernel a:0x8000000000093624-0x800000000009362c] |
| The read after the last interrupt node ends the interrupt loop. | [OFW-4.93 lv2_kernel a:0x80000000000935cc-0x80000000000935d4] |
| The handler of type 4 reads the type and then the data of each register region until a type read fails. | [OFW-4.93 lv2_kernel a:0x80000000000934d4-0x8000000000093568] |
| The read after the last region ends the region loop. | [OFW-4.93 lv2_kernel a:0x8000000000093550-0x800000000009356c] |
| The handler maps a region of type 3 as region 1 and a region of type 4 as region 2, with v1 as the address and v2 as the size. | [OFW-4.93 lv2_kernel a:0x8000000000093518-0x8000000000093538] [OFW-4.93 lv2_kernel a:0x8000000000093600-0x800000000009360c] |
| The handler of a later device of type 4 reads `bus.1.dev.2.id` and gives it to its device object. | [OFW-4.93 lv2_kernel a:0x8000000000093484-0x8000000000093490] |
| The handler of type 6 reads `bus.1.dev.3.id`. | [OFW-4.93 lv2_kernel a:0x8000000000093318-0x8000000000093328] |
| The handler of type 6 then reads `bus.1.dev.3.reg.0.type`. After a failed read, it skips the region and reads interrupt 0. | [OFW-4.93 lv2_kernel a:0x8000000000093364-0x8000000000093380] |
| The handler of type 6 keeps v2 of interrupt 0 at +128 of its device object when v1 is 5. | [OFW-4.93 lv2_kernel a:0x8000000000093380-0x80000000000933ac] |

## The 4.93 kernel's system node reads

| Fact | Citation |
| --- | --- |
| The kernel stores both values of `ss.param.debug.support`. | [OFW-4.93 lv2_kernel a:0x8000000000050a70-0x8000000000050a80] |
| lpar 1's update manager sets both values of `ss.param.debug.support` to all-ones unless the unit's target id is 0x81 or 0x82. | [OFW-4.93 lv1 a:0x4F4874-0x4F48E4] |
| The reader of `ss.param.update.status` stores only the low byte of v1, and does not store v2. | [OFW-4.93 lv2_kernel a:0x8000000000050b24-0x8000000000050b50] |
| The constructor that the 4.93 boot runs, a caller of that reader, compares the byte with 0xFF. | [OFW-4.93 lv2_kernel a:0x80000000000a1f84-0x80000000000a1fa0] |
| The reader of `sys.flash.ext` keeps only r4. It returns 1 for a status 0 answer only when bit 1 of r4 is clear. | [OFW-4.93 lv2_kernel a:0x8000000000050e18-0x8000000000050e48] |
| Only a return of 1 leads to the `sys.flash.boot` read. | [OFW-4.93 lv2_kernel a:0x800000000004f23c-0x800000000004f24c] |
| The 4.93 boot reads `sys.hw.config` in the constructor that keeps v1 at +8 of its object. | [OFW-4.93 lv2_kernel a:0x80000000000a1f3c-0x80000000000a1f7c] |
| A second function reads `sys.hw.config` and keeps two bits of v1. | [OFW-4.93 lv2_kernel a:0x8000000000287764-0x8000000000287774] |
| A third function reads `sys.hw.config` and tests only the sign of v1. | [OFW-4.93 lv2_kernel a:0x80000000000b3ec0-0x80000000000b3ed0] |

## `get_logical_ppe_id`

| Fact | Citation |
| --- | --- |
| The 4.93 row of `LOGICAL_PPE_ID_HANDLERS` holds the handler's address. | [OFW-4.93 lv1 a:0x2E8F38] |
| The handler puts 0, `LV1_SUCCESS`, in r3. | [OFW-4.93 lv1 a:0x2E9024] |
| The handler loads the doubleword at +72 of the logical PPE object that the caller's lv1 context names at HSPRG0 - 0x67F0. | [OFW-4.93 lv1 a:0x2E8FA8-0x2E8FC0] |
| The handler stores that doubleword in the return slot of r4, HSPRG0 - 0x6A38. | [OFW-4.93 lv1 a:0x2E8FC4] |
| The vector's entry zeroes the return slots. | [OFW-4.93 lv1 a:0x0C08] |

## The logical PPE id

| Fact | Citation |
| --- | --- |
| The object constructor at 0x2CC64C gives the object table's allocator at 0x2CA258 the address of +72 of the object. | [OFW-4.93 lv1 a:0x2CC64C] [OFW-4.93 lv1 a:0x2CA258] [OFW-4.93 lv1 a:0x2CC6E0] [OFW-4.93 lv1 a:0x2CC6EC] |
| The logical PPE constructor at 0x2E0DF8 calls the object constructor. | [OFW-4.93 lv1 a:0x2E0DF8] [OFW-4.93 lv1 a:0x2E0E58] |
| The logical PPE constructor has two callers. | [OFW-4.93 lv1 a:0x2E7D94] [OFW-4.93 lv1 a:0x2E854C] |
| The first caller is in the function at 0x2E7754, which takes a partition that already exists from its argument. | [OFW-4.93 lv1 a:0x2E7754] [OFW-4.93 lv1 a:0x2E796C] |
| The function at 0x2994D8 calls the function at 0x2E7754. | [OFW-4.93 lv1 a:0x2994D8] [OFW-4.93 lv1 a:0x2E7754] [OFW-4.93 lv1 a:0x299500] |
| The table entry at 0x35F780 pairs the number 5 with the function descriptor of the function at 0x2994D8. | [OFW-4.93 lv1 a:0x35F780] |

## The logical PPE id of the GameOS partition

| Fact | Citation |
| --- | --- |
| Linux passes the r4 of `lv1_get_logical_ppe_id` as the PU id word of `bi.pu.<id>.rm_size`. | Linux `arch/powerpc/platforms/ps3/repository.c`, `ps3_repository_read_mm_info` |
| At 4.93, the record of each hardware thread holds the same logical PPE id. | `LOGICAL_PPE_RECORD_CAPTURE` |

## The DABR and the DABRX

| Fact | Citation |
| --- | --- |
| The DABR holds the breakpoint's doubleword address and its BT, DW and DR bits. | [PPC-Book3 p:40 s:4.7] |
| The DABRX holds the BTI bit and the three PRIVM bits HYP, PNH and PRO. | [PPC-Book3 p:40 s:4.7] |
| Each PPE thread has its own DABR. | [CBE-Handbook p:250 s:9.5.3.1] |

## `set_dabr`

| Fact | Citation |
| --- | --- |
| The 4.93 row of `SET_DABR_HANDLERS` holds the handler's address. | [OFW-4.93 lv1 a:0x2EB4C8] |
| The handler first refuses an r4 with a bit outside `SET_DABR_DABRX_ALLOWED`. | [OFW-4.93 lv1 a:0x2EB550-0x2EB55C] |
| The handler then refuses an r4 with no bit of `DABRX_PRIVM`. | [OFW-4.93 lv1 a:0x2EB560-0x2EB568] |
| For an r4 that passes both checks, the handler calls the set routine with the caller's lv1 context, r3 and r4. | [OFW-4.93 lv1 a:0x2EB56C-0x2EB580] |
| The set routine writes r3 to the DABR and r4 to the DABRX of the calling thread. | [OFW-4.93 lv1 a:0x2C3780-0x2C3790] |
| The set routine keeps r3 at +384 and r4 at +392 of the caller's lv1 context. | [OFW-4.93 lv1 a:0x2C3780-0x2C3790] |
| The handler then returns 0. | [OFW-4.93 lv1 a:0x2EB57C] |
| The handler returns the r3 that it builds in r31, and writes no return slot. | [OFW-4.93 lv1 a:0x2EB5E8] |
| The vector's entry zeroes the return slots. | [OFW-4.93 lv1 a:0x0C08] |

## The 4.93 kernel's calls of `set_dabr`

| Fact | Citation |
| --- | --- |
| The kernel calls `set_dabr` as it switches to a thread whose DABR value differs from the last value that it set. | [OFW-4.93 lv2_kernel a:0x8000000000276178-0x8000000000276198] [OFW-4.93 lv2_kernel a:0x8000000000276AD8-0x8000000000276AF8] |
| Each call passes the thread's value in r3 and `DABRX_PRO` in r4. | [OFW-4.93 lv2_kernel a:0x8000000000276178-0x8000000000276198] [OFW-4.93 lv2_kernel a:0x8000000000276AD8-0x8000000000276AF8] |

## `get_rtc`

| Fact | Citation |
| --- | --- |
| The 4.93 row of `GET_RTC_HANDLERS` holds the handler's address. | [OFW-4.93 lv1 a:0x2F75B8] |
| The handler first tests the protocol version global. A version other than 1 returns 0 in r3, r4 and r5. | [OFW-4.93 lv1 a:0x2F7648-0x2F765C] [OFW-4.93 lv1 a:0x2F7934-0x2F7948] |
| The image holds -1 in the protocol version global. | [OFW-4.93 lv1 a:0x35B448-0x35B44F] |
| At -1, the test first puts the value of lv1's setting `sys.syscon.protocol_version` in the global, or 0 when the lookup fails. It then tests that value. | [OFW-4.93 lv1 a:0x20A120-0x20A188] [OFW-4.93 lv1 a:0x31DF28] |
| The handler subtracts the millisecond clock of its last system controller read from the millisecond clock now. | [OFW-4.93 lv1 a:0x2F7670-0x2F7684] |
| A difference of at most `GET_RTC_KEPT_MS` returns 0 in r3 and the kept pair in r4 and r5. | [OFW-4.93 lv1 a:0x2F7824-0x2F7848] |
| A larger difference sends a request to the system controller and waits for the reply. | [OFW-4.93 lv1 a:0x2F7688-0x2F77AC] |
| When the reply arrives, the handler reads the time base. | [OFW-4.93 lv1 a:0x2F77B0-0x2F77B8] |
| For a good reply, the handler keeps the clock word and the time base, and returns them in r4 and r5. | [OFW-4.93 lv1 a:0x2F7918-0x2F7944] |
| The handler stores the millisecond clock of the read when the send returns, before it checks the request or the reply. | [OFW-4.93 lv1 a:0x2F7764-0x2F7770] |
| The kept pair and the millisecond clock of the last read are zero in the image. | [OFW-4.93 lv1 a:0x373E28-0x373E3F] |
| The TOC slots that locate the kept pair and the millisecond clock of the last read have no reader other than the handler. | [OFW-4.93 lv1 a:0x358AA8-0x358ABF] |

## The system controller read

| Fact | Citation |
| --- | --- |
| A read that is in progress on another thread returns `LV1_BUSY`. | [OFW-4.93 lv1 a:0x2F76B0-0x2F76BC] [OFW-4.93 lv1 a:0x2F7968-0x2F7984] |
| A request or a reply that fails lv1's checks returns `LV1_INTERNAL_ERROR`. | [OFW-4.93 lv1 a:0x2F780C-0x2F7820] |
| A reply whose status byte is not 0 returns `LV1_HARDWARE_ERROR`. | [OFW-4.93 lv1 a:0x2F78F8-0x2F7914] |
| On a failed read, the vector's entry zeroes the return slots. | [OFW-4.93 lv1 a:0x0C08] |

## The clock word

| Fact | Citation |
| --- | --- |
| `read_rtc` returns the word of `lv1_get_rtc`, and `ps3_get_boot_time` adds the os area's `rtc_diff` to it. | Linux `arch/powerpc/platforms/ps3/time.c`, `read_rtc` and `ps3_get_boot_time` |
| `struct os_area_params` gives `rtc_diff` as the seconds between 1970 and the word. | Linux `arch/powerpc/platforms/ps3/os-area.c`, `struct os_area_params` |
| The comment of `struct os_area_params` says that the word is read-only and approximates seconds since 2000-01-01 00:00:00 UTC. | Linux `arch/powerpc/platforms/ps3/os-area.c`, `struct os_area_params` |
| Linux's rtc driver keeps the set time less the word as `rtc_diff`, and does not change the word. | Linux `drivers/rtc/rtc-ps3.c`, `ps3_set_time` |

## The time-base clock global

| Fact | Citation |
| --- | --- |
| The image holds 0 in the time-base clock global. | [OFW-4.93 lv1 a:0x372148-0x37214F] |
| The first call of the millisecond clock stores lv1's `be.0.tb_clk` setting divided by 100000 in the global. | [OFW-4.93 lv1 a:0x2B9BD0-0x2B9C20] [OFW-4.93 lv1 a:0x31DE78] |
