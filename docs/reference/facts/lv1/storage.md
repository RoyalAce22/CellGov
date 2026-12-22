# The storage hypercalls

The facts of the storage hypercalls: `storage_read`, `storage_write`,
`storage_send_device_command`, `storage_get_async_status`,
`storage_create_region`, `storage_delete_region`,
`storage_set_region_acl` and `storage_get_region_acl`, and of lv1's
storage device registration. The facts come from the 4.93 `lv1.self`
and the 4.93 LV2 kernel, decrypted offline and read with
`cellgov dev disasm`, and from captures of the reference console. The
repository holds no byte of either image. The ABI facts are in the
`storage` modules of `cellgov_ps3_abi::lv1`, and the handlers are in
the storage group of `cellgov_lv1`.

## `storage_write`

| Fact | Citation |
| --- | --- |
| The live table's entry of hypercall 246 is the handler. | [OFW-4.93 lv1 a:0x308A08] |
| The handler zeroes the return slot of r4, and calls the storage write core with the caller's partition, r3 to r8 and the slot's address. | [OFW-4.93 lv1 a:0x308AB4-0x308AF0] |
| The storage write core starts at 0x251340. | [OFW-4.93 lv1 a:0x251340] |
| The core checks the device id and the device's state, then calls slot 33 of the device's virtual table, the write method, and returns its status. | [OFW-4.93 lv1 a:0x251470] |
| Seven storage device classes share the write method at 0x254CB4. | [OFW-4.93 lv1 a:0x254CB4] |
| The shared write method checks the flags, the flash alignment and the region, then calls the region access check at 0x25B5AC. | [OFW-4.93 lv1 a:0x25B5AC] |
| For device id -1, the core uses the storage bus object as the device. | [OFW-4.93 lv1 a:0x2514C0] |
| The storage bus object's class has the virtual table at 0x35DD30. | [OFW-4.93 lv1 a:0x35DD30] |
| Slot 33 of that table is the notification write method at 0x25A664. | [OFW-4.93 lv1 a:0x25A664] |
| The handler returns the core's r3 zero-extended. | [OFW-4.93 lv1 a:0x308B58] |

## The notification write

| Fact | Citation |
| --- | --- |
| For device -1, the core asks the storage bus object's ready method, slot 6. A false answer gives `STORAGE_WRITE_NOT_READY_STATUS`. | [OFW-4.93 lv1 a:0x2513B8-0x2513CC] [OFW-4.93 lv1 a:0x2513F8] |
| The ready method returns true when one of the bus's two open slots holds the caller's partition and has its used byte set. | [OFW-4.93 lv1 a:0x25477C-0x2547FC] |
| The method refuses a start sector, a sector count or flags other than `NOTIFY_WRITE_START_SECTOR`, `NOTIFY_WRITE_SECTOR_COUNT` and `NOTIFY_WRITE_FLAGS` with `NOTIFY_WRITE_BAD_REQUEST_STATUS`. It does not read the region id. | [OFW-4.93 lv1 a:0x25A664-0x25A6B8] |
| The method then translates the `NOTIFY_BUFFER_BYTES` bytes at r8. | [OFW-4.93 lv1 a:0x25A6F0-0x25A708] |
| The translation refuses an address outside the partition's memory, and a buffer that ends past its memory region. | [OFW-4.93 lv1 a:0x254484-0x2545A0] |
| The translation compares the bytes left in the region with the length, and returns `NOTIFY_WRITE_BUFFER_PAST_REGION_STATUS` for a buffer that ends past the region. | [OFW-4.93 lv1 a:0x254520-0x254538] [OFW-4.93 lv1 a:0x254500] |
| The method returns the translation's status. | [OFW-4.93 lv1 a:0x25A700-0x25A708] |
| The method refuses a doubleword at +0 of the buffer other than `NOTIFY_WRITE_COMMAND` with `NOTIFY_WRITE_BAD_REQUEST_STATUS`. It keeps the doubleword at `NOTIFY_EVENT_MASK_OFFSET` as the event mask. | [OFW-4.93 lv1 a:0x25A70C-0x25A720] |
| For a partition other than 1, the method stores the event mask at +48 of the partition's open record. | [OFW-4.93 lv1 a:0x25A728-0x25A7AC] [OFW-4.93 lv1 a:0x25A8CC-0x25A8D4] |
| For partition 1, the method stores 5 there. | [OFW-4.93 lv1 a:0x25A8D8-0x25A8E0] |
| Before the store, the method asks the ready method again, and returns -6 for a false answer. | [OFW-4.93 lv1 a:0x25A75C-0x25A77C] |
| The method returns -32768 when no record in the bus's list holds the partition. | [OFW-4.93 lv1 a:0x25A7B0] |
| The request function gives the request the lowest of `NOTIFY_REQUEST_TAGS` tags that no request holds, and stores the tag in the return slot of r4. | [OFW-4.93 lv1 a:0x25398C-0x253A04] |
| When requests hold every tag, the request function returns `NOTIFY_REQUESTS_FULL_STATUS`. | [OFW-4.93 lv1 a:0x25398C-0x253A04] |
| The request function keeps one bit for each tag at +2680 of the bus object, and refuses a request when that doubleword is 0xFFFF. | [OFW-4.93 lv1 a:0x25398C-0x2539CC] |
| The completion function completes the request with `NOTIFY_COMPLETION_STATUS` while the bus is in `STORAGE_BUS_COMPLETING_STATE`. | [OFW-4.93 lv1 a:0x25A82C-0x25A838] [OFW-4.93 lv1 a:0x256464-0x256494] |
| For a port with a reference in the partition's slot, the completion function then calls the event function with that port. | [OFW-4.93 lv1 a:0x256498-0x25654C] |
| The method then returns the request function's r3, which is 0. | [OFW-4.93 lv1 a:0x25A810-0x25A83C] [OFW-4.93 lv1 a:0x25A6BC-0x25A6C0] |

## The buffer translation

| Fact | Citation |
| --- | --- |
| The translation finds the partition's memory region that holds the address. | [OFW-4.93 lv1 a:0x2544D4-0x2544E8] |
| The translation checks that the bytes end in the region. | [OFW-4.93 lv1 a:0x254520-0x254538] |
| The translation finds the page of the address's offset in the region, and adds the offset in that page to the page's address. | [OFW-4.93 lv1 a:0x25453C-0x25457C] |

## The 4.93 kernel's call of `storage_write`

| Fact | Citation |
| --- | --- |
| The kernel's `sc` for the call is at 0x80000000000AE250. | [OFW-4.93 lv2_kernel a:0x80000000000ae250] |
| The kernel passes -1 in r3, 0 in r4, r5 and r7, 1 in r6, and in r8 a buffer with 0 at +0 and 2 at +8. | [OFW-4.93 lv2_kernel a:0x80000000000ae1dc-0x80000000000ae24c] |
| For an r3 of 0, the kernel keeps r4 as the request's tag. | [OFW-4.93 lv2_kernel a:0x80000000000ae254-0x80000000000ae278] |

## `storage_read`

| Fact | Citation |
| --- | --- |
| The live table's entry of hypercall 245 is the handler. | [OFW-4.93 lv1 a:0x308B88] |
| The handler zeroes the return slot of r4, HSPRG0 - 0x6A38. | [OFW-4.93 lv1 a:0x308C58] |
| The handler calls the read core with the caller's partition, r3 to r8 and the slot's address. | [OFW-4.93 lv1 a:0x308C48-0x308C70] |
| The handler returns the core's r3 zero-extended. | [OFW-4.93 lv1 a:0x308CD8] |
| The read core starts at 0x2514C8. | [OFW-4.93 lv1 a:0x2514C8] |
| The core returns `STORAGE_READ_NO_DEVICE_STATUS` for a device id above 6 other than -1, and for a device whose object pointer is null. | [OFW-4.93 lv1 a:0x2514D8-0x25153C] [OFW-4.93 lv1 a:0x2515BC-0x2515C0] |
| The object pointers are a table of doublewords at +3816 of the storage bus object, indexed by the device id. | [OFW-4.93 lv1 a:0x2514E0] [OFW-4.93 lv1 a:0x251510] [OFW-4.93 lv1 a:0x25152C] |
| For device -1, the core uses the storage bus object as the device. | [OFW-4.93 lv1 a:0x251648-0x25164C] |
| The core asks the device's ready method, slot 6 of its virtual table. A false answer gives `STORAGE_READ_NOT_READY_STATUS`. | [OFW-4.93 lv1 a:0x251540-0x251584] |
| Otherwise the core calls slot 32 of the virtual table and returns that method's r3. | [OFW-4.93 lv1 a:0x2515F8-0x25161C] |
| For the bus object, slot 32 is the notification read method at 0x2592E4. | [OFW-4.93 lv1 a:0x2592E4] [OFW-4.93 lv1 a:0x35DE30-0x35DE34] [OFW-4.93 lv1 a:0x3355B0-0x3355B4] |

## The notification read

| Fact | Citation |
| --- | --- |
| The method holds the lock at +3576 of the bus object. | [OFW-4.93 lv1 a:0x259324-0x259348] |
| The method first refuses a start sector, a sector count or flags other than `NOTIFY_READ_START_SECTOR`, `NOTIFY_READ_SECTOR_COUNT` and `NOTIFY_READ_FLAGS` with `NOTIFY_READ_BAD_REQUEST_STATUS`. It does not read the region id. | [OFW-4.93 lv1 a:0x25934C] [OFW-4.93 lv1 a:0x259354] [OFW-4.93 lv1 a:0x25935C] [OFW-4.93 lv1 a:0x2593DC] |
| The method then walks the open records from +3552 for the caller's partition, at +40 of each record. No record that holds it gives `NOTIFY_READ_NO_RECORD_STATUS`. | [OFW-4.93 lv1 a:0x259364-0x259394] |
| Under the lock at +2672, the method then gives the request a tag through the storage write's request function. | [OFW-4.93 lv1 a:0x2593E4-0x259440] |
| The request function stores the tag in the return slot of r4. When requests hold every tag, the method returns the function's `NOTIFY_REQUESTS_FULL_STATUS`. | [OFW-4.93 lv1 a:0x2593E4-0x259440] |
| The method then translates the `NOTIFY_BUFFER_BYTES` bytes at r8 through the storage write's translation, and returns the translation's status. The request keeps its tag, and r4 holds it. | [OFW-4.93 lv1 a:0x259444-0x259460] |
| The method then takes the record's event mask at +48. | [OFW-4.93 lv1 a:0x259464] |
| With `NOTIFY_READ_TYPE0_EVENT_BIT` set, while the record's index at +56 is below the bus's count at +3784, the method reports a type-0 event. | [OFW-4.93 lv1 a:0x25946C-0x259520] |
| Otherwise, with `NOTIFY_READ_DEVICE_EVENT_BIT` set, while the record's index at +64 is below the bus's device-ready count at +3792, the method reports the device of the table entry at that index. | [OFW-4.93 lv1 a:0x259524-0x2595E8] |
| Otherwise, with `NOTIFY_READ_QUEUED_EVENT_BIT` set, while the record's queue at +1392 holds an event, the method reports that event. | [OFW-4.93 lv1 a:0x2595EC-0x2596E4] |
| Otherwise the request waits: the method stores the buffer's real address at +72 of the record and the tag at +80, and returns 0. | [OFW-4.93 lv1 a:0x259704-0x259714] |
| The open of the bus makes the record with 0 at +48, +56 and +64, and with 0 at +72 and +80. | [OFW-4.93 lv1 a:0x259208-0x259214] [OFW-4.93 lv1 a:0x25911C-0x259144] |

## The device report

| Fact | Citation |
| --- | --- |
| For a record whose partition is not 1, the report first runs lv1's storage device registration of the entry's device. | [OFW-4.93 lv1 a:0x259540-0x25955C] |
| The report writes `NOTIFY_READ_DEVICE_EVENT` at +0 of the buffer, and the four doublewords of the 32-byte table entry at +3592 of the bus object from `NOTIFY_READ_ENTRY_OFFSET`. | [OFW-4.93 lv1 a:0x259560-0x2595CC] |
| The report stores 0 at +72 of the record, and adds 1 to the index at +64. | [OFW-4.93 lv1 a:0x25957C] [OFW-4.93 lv1 a:0x2595D0-0x2595D8] |
| The report completes the request with `NOTIFY_READ_COMPLETION_STATUS` through the storage write's completion function, which also sends the event on the partition's port. The report then returns 0. | [OFW-4.93 lv1 a:0x259588] [OFW-4.93 lv1 a:0x2595DC-0x2595E4] |
| While the bus is in `STORAGE_BUS_COMPLETING_STATE`, the completion function completes the request in the call, and sends the event. | [OFW-4.93 lv1 a:0x256464-0x256470] [OFW-4.93 lv1 a:0x256484-0x256494] [OFW-4.93 lv1 a:0x256498-0x25654C] |

## The 4.93 kernel's call of `storage_read`

| Fact | Citation |
| --- | --- |
| The kernel's `sc` for the call is at 0x80000000000AE408. | [OFW-4.93 lv2_kernel a:0x80000000000ae408] |
| The kernel passes -1 in r3, 0 in r4, r5 and r7, 1 in r6, and the buffer in r8. | [OFW-4.93 lv2_kernel a:0x80000000000ae3ec-0x80000000000ae404] |

## `storage_send_device_command`

| Fact | Citation |
| --- | --- |
| The live table's entry of hypercall 248 is the handler. | [OFW-4.93 lv1 a:0x3094E4] |
| The handler zeroes the return slot of r4, HSPRG0 - 0x6A38, and calls the command core with the caller's partition, r3 to r8 and the slot's address. | [OFW-4.93 lv1 a:0x309590-0x3095CC] |
| The handler returns the core's r3 zero-extended. | [OFW-4.93 lv1 a:0x309634] |
| The command core starts at 0x251BE0. | [OFW-4.93 lv1 a:0x251BE0] |
| The core returns `SEND_COMMAND_NO_DEVICE_STATUS` for a device id above 6 other than -1, and for a device whose object pointer at +3816 of the storage bus object is null. | [OFW-4.93 lv1 a:0x251BF0-0x251C54] [OFW-4.93 lv1 a:0x251CD4-0x251CD8] |
| For device -1, the core uses the storage bus object. | [OFW-4.93 lv1 a:0x251D68-0x251D6C] |
| The core asks the device's ready method, slot 6 of its virtual table. A false answer gives `SEND_COMMAND_NOT_READY_STATUS`. | [OFW-4.93 lv1 a:0x251C58-0x251CA0] |
| Otherwise the core calls slot 34 of the virtual table, and returns that method's r3. | [OFW-4.93 lv1 a:0x251D10-0x251D3C] |

## The device of type 5

| Fact | Citation |
| --- | --- |
| Device 2's object holds the method table 0x35E370 at +0. | `STORAGE_DEVICE_OPEN_CAPTURE` |
| Slot 6 of the table holds the descriptor 0x338778. | [OFW-4.93 lv1 a:0x35E3A0-0x35E3A4] |
| The entry of the descriptor 0x338778 is the ready method of the storage bus. | [OFW-4.93 lv1 a:0x338778-0x33877C] |
| The ready method tests the two open slots of the object for the caller's partition. | [OFW-4.93 lv1 a:0x25477C-0x2547FC] |
| Slot 34 of the table holds the descriptor 0x334DB8. | [OFW-4.93 lv1 a:0x35E480-0x35E484] |
| The entry of the descriptor 0x334DB8 is the request method 0x256CD4. | [OFW-4.93 lv1 a:0x334DB8-0x334DBC] |
| Slot 48 of the table holds the descriptor 0x337998. | [OFW-4.93 lv1 a:0x35E4F0-0x35E4F4] |
| The entry of the descriptor 0x337998 is the command method 0x27302C. | [OFW-4.93 lv1 a:0x337998-0x33799C] |

## The request method

| Fact | Citation |
| --- | --- |
| Under the lock at +2672 of the object, the request method first gives the request a tag through the request function of the storage write. | [OFW-4.93 lv1 a:0x256D2C-0x256D6C] |
| The request function keeps one bit for each tag at +2680 of the object. | [OFW-4.93 lv1 a:0x25398C-0x253A04] |
| The request function returns `SEND_COMMAND_TAGS_FULL_STATUS` when each of the `SEND_COMMAND_TAGS` tags is held. Otherwise it stores the lowest free tag in the return slot of r4. | [OFW-4.93 lv1 a:0x25398C-0x253A04] |
| The request function stores the tag in the return slot of r4. | [OFW-4.93 lv1 a:0x253A04] |
| The request method returns the function's failure status. | [OFW-4.93 lv1 a:0x256D84-0x256DC8] |
| Before it gives the tag, for a full r8 other than 0, the request function checks the data buffer. | [OFW-4.93 lv1 a:0x2539D0-0x2539D4] [OFW-4.93 lv1 a:0x251D14-0x251D18] |
| The function at 0x2284C8 walks a list of addresses for the device. | [OFW-4.93 lv1 a:0x2284C8] |
| When that list does not hold the address, the request function finds the memory region with the function at 0x2CE74C. | [OFW-4.93 lv1 a:0x253AB8-0x253AE0] [OFW-4.93 lv1 a:0x2CE74C] |
| No region, or a region with too few bytes, gets `LV1_NO_ENTRY`. | [OFW-4.93 lv1 a:0x253B18-0x253B1C] [OFW-4.93 lv1 a:0x253B34-0x253B48] [OFW-4.93 lv1 a:0x253BC0] |
| A region whose class at +72 is not the class of the TOC slot 0x354580 gets `LV1_TYPE_MISMATCH`. | [OFW-4.93 lv1 a:0x253B20-0x253B30] |
| The TOC slot 0x354580 holds the same class as the slot that `net_set_interrupt_status_indicator` checks, in `network.md`, section `The indicator address`. | [OFW-4.93 lv1 a:0x354580] [OFW-4.93 lv1 a:0x359920] |
| The request method then calls the command method with the low words of the command id, the command length and the data length. | [OFW-4.93 lv1 a:0x256DCC-0x256E00] |
| When the command method returns 0, the request method clears the top bit of the return slot and returns 0. | [OFW-4.93 lv1 a:0x256E10-0x256E58] |
| Otherwise the request method frees the tag and returns the command method's status, sign-extended. It does not write the return slot. | [OFW-4.93 lv1 a:0x256E5C-0x256EF0] |
| The vector loads r4 from the return slot. | [OFW-4.93 lv1 a:0x1044] |

## The command dispatcher

| Fact | Citation |
| --- | --- |
| The command method passes the tag and the mode 0 to the command dispatcher 0x272BE4. | [OFW-4.93 lv1 a:0x273038-0x273044] |
| The command method loads the tag from the return slot of r4. | [OFW-4.93 lv1 a:0x273038] |
| The dispatcher first returns `SEND_COMMAND_BAD_REQUEST_STATUS` for a command id that `command_accepted` refuses. | [OFW-4.93 lv1 a:0x272C7C-0x272CAC] |
| For a command length other than 0, the dispatcher then translates the command buffer through the storage write's translation. A failure gives `SEND_COMMAND_BAD_REQUEST_STATUS`. | [OFW-4.93 lv1 a:0x272DD0-0x272DF4] |
| For a data length other than 0, the dispatcher then translates the data buffer. A failure leaves the data buffer's real address 0. | [OFW-4.93 lv1 a:0x272DF8-0x272E1C] |
| For mode 0, the dispatcher then asks lv1's policy whether the partition may send the command. A refusal gives `SEND_COMMAND_DENIED_STATUS`. | [OFW-4.93 lv1 a:0x272F84-0x273000] |
| In the policy query, command 1 adds the byte at +0 of the command buffer, and command 2 adds the byte at +11. | [OFW-4.93 lv1 a:0x272F84-0x273000] |
| While the current slot of the object's ring of 16 command slots at +6272 is free and the controller at +5688 is idle, the dispatcher starts the command and returns 0. | [OFW-4.93 lv1 a:0x272D20-0x272D44] [OFW-4.93 lv1 a:0x272E20-0x272E80] |
| Otherwise the dispatcher queues the command in a free slot, or returns `SEND_COMMAND_TAGS_FULL_STATUS` when no slot is free. | [OFW-4.93 lv1 a:0x272D48-0x272DCC] |
| The start keeps the tag at +5744 of the object and the partition at +7752. | [OFW-4.93 lv1 a:0x272158] [OFW-4.93 lv1 a:0x272194] |
| The start selects the command's case through the table at 0x2721B8. | [OFW-4.93 lv1 a:0x272198-0x2721B4] |
| The table's entry for `CONTROLLER_QUERY_COMMAND` selects the case at 0x272990. | [OFW-4.93 lv1 a:0x272220] |

## The controller query

| Fact | Citation |
| --- | --- |
| For a data length below `CONTROLLER_QUERY_DATA_BYTES`, or a data buffer that the translation refused, the case completes the request with `CONTROLLER_QUERY_BAD_DATA_COMPLETION`. | [OFW-4.93 lv1 a:0x272990-0x27299C] [OFW-4.93 lv1 a:0x27227C-0x2722A8] |
| Otherwise the case calls the controller's query function with the real addresses of the three words at +0, +4 and +8 of the data buffer. | [OFW-4.93 lv1 a:0x2729A0-0x2729BC] |
| The query function returns `CONTROLLER_BUSY_COMPLETION` while the word at +16 of the controller is 0. The case then completes the request with that status. | [OFW-4.93 lv1 a:0x25F8B0-0x25F8BC] [OFW-4.93 lv1 a:0x272580-0x272584] |
| Otherwise the query function stores 0 at +16 of the controller. | [OFW-4.93 lv1 a:0x25F90C-0x25F918] |
| The query function keeps the reply function 0x27305C at +136 of the controller. | [OFW-4.93 lv1 a:0x2729A4] [OFW-4.93 lv1 a:0x3379B0-0x3379B4] [OFW-4.93 lv1 a:0x25F964] |
| The query function stores 0 in each of the three words. | [OFW-4.93 lv1 a:0x25F984-0x25F98C] |
| The query function then sends the query to the controller. | [OFW-4.93 lv1 a:0x25F990] |
| One path of the send stores to the controller's registers through caching-inhibited real addresses. | [OFW-4.93 lv1 a:0x26A0DC-0x26A108] |
| The reply function completes the request under the tag at +5744 with the reply's status. | [OFW-4.93 lv1 a:0x273080-0x2730A0] |

## The controller query's state after boot

| Fact | Citation |
| --- | --- |
| The policy check passes the query of the game OS partition: the first record of the table's entry 1 matches the partition's `ss.laid` value and passes each command. | `CONTROLLER_QUERY_CAPTURE` |
| The current slot of device 2's ring is ready, and its controller is idle. | `CONTROLLER_QUERY_CAPTURE` |
| Device 2 holds no request tag. | `CONTROLLER_QUERY_CAPTURE` |

## The 4.93 kernel's calls of `storage_send_device_command`

| Fact | Citation |
| --- | --- |
| The kernel's `sc` for the call is at 0x80000000000AB390. | [OFW-4.93 lv2_kernel a:0x80000000000ab390] |
| The kernel passes in r3 the device id at +152 of its device object, and in r4, r6 and r8 the command id, the command length and the data length, zero-extended. | [OFW-4.93 lv2_kernel a:0x80000000000ab36c-0x80000000000ab38c] |
| The kernel passes in r5 the command buffer's address, which the kernel's translation gives. | [OFW-4.93 lv2_kernel a:0x80000000000ab53c-0x80000000000ab544] |
| The kernel passes in r7 the data buffer's address, which the same translation gives. | [OFW-4.93 lv2_kernel a:0x80000000000ab438-0x80000000000ab440] |
| For an r3 of 0, the kernel keeps r4 as the request's tag. | [OFW-4.93 lv2_kernel a:0x80000000000ab4d8-0x80000000000ab4e0] [OFW-4.93 lv2_kernel a:0x80000000000ab3a8-0x80000000000ab3c4] |
| A second `sc` at 0x80000000000AB528 passes the same inputs. | [OFW-4.93 lv2_kernel a:0x80000000000ab528] [OFW-4.93 lv2_kernel a:0x80000000000ab50c-0x80000000000ab524] |

## `storage_get_async_status`

| Fact | Citation |
| --- | --- |
| The live table's entry of hypercall 249 is the handler. | [OFW-4.93 lv1 a:0x3093AC] |
| The handler zeroes the return slots of r4 and r5, HSPRG0 - 0x6A38 and HSPRG0 - 0x6A30. It calls the status core with the caller's partition, r3 and the addresses of the two slots. | [OFW-4.93 lv1 a:0x309430-0x309460] |
| The handler returns the core's r3 zero-extended. | [OFW-4.93 lv1 a:0x3094C8] |
| The vector's entry zeroes the other return slots. | [OFW-4.93 lv1 a:0x0C08] |
| The status core starts at 0x251E9C. It reads the storage bus object from the global at 0x368388, as the write core does. | [OFW-4.93 lv1 a:0x251E9C] |
| For device -1, the core uses the bus object as the device. | [OFW-4.93 lv1 a:0x251FC0-0x251FC4] |
| The core returns `ASYNC_STATUS_NO_DEVICE_STATUS` for a device id above 6 other than -1, and for a device whose object pointer is null. | [OFW-4.93 lv1 a:0x251EAC-0x251EF0] [OFW-4.93 lv1 a:0x251F54-0x251F58] |
| The core asks the device's ready method, slot 6 of its virtual table. A false answer gives `ASYNC_STATUS_NOT_READY_STATUS`. | [OFW-4.93 lv1 a:0x251EF4-0x251F30] |
| Slot 6 of the bus object's virtual table is the method at 0x25477C. | [OFW-4.93 lv1 a:0x35DD60-0x35DD64] [OFW-4.93 lv1 a:0x25477C] [OFW-4.93 lv1 a:0x338778-0x33877C] |
| The storage write's ready check asks the same slot. | [OFW-4.93 lv1 a:0x2513B8-0x2513CC] |
| Otherwise the core calls slot 35 of the virtual table with the device, the partition, the two slot addresses and the kind `ASYNC_STATUS_KIND`. It returns that method's r3. | [OFW-4.93 lv1 a:0x251F0C-0x251F24] [OFW-4.93 lv1 a:0x251F80-0x251FA4] |
| For the bus object, slot 35 is the status method at 0x255DF8. | [OFW-4.93 lv1 a:0x255DF8] [OFW-4.93 lv1 a:0x35DE48-0x35DE4C] [OFW-4.93 lv1 a:0x334D40-0x334D44] |

## The status method of the storage bus

| Fact | Citation |
| --- | --- |
| The method holds the lock at +2672 of the bus object. | [OFW-4.93 lv1 a:0x255E20-0x255E44] |
| The method walks the 16 request entries at +2688, 48 bytes each, from tag 0. | [OFW-4.93 lv1 a:0x255E48-0x255E70] |
| The method takes the first entry whose completed byte at +40 is set. | [OFW-4.93 lv1 a:0x255E74-0x255E7C] |
| The entry's partition at +0 must be the caller's. | [OFW-4.93 lv1 a:0x255E80-0x255E8C] |
| The entry's kind byte at +41 must be the core's kind. | [OFW-4.93 lv1 a:0x255E90-0x255E98] |
| For that entry, the method stores the tag in the slot of r4 and the status at +24 in the slot of r5. | [OFW-4.93 lv1 a:0x255E9C-0x255EAC] |
| When the tag's bit of the request bitmap at +2680 is set, the method clears the bit. It releases the memory object at +8 when there is one, and zeroes +0, the kind byte and the completed byte. | [OFW-4.93 lv1 a:0x255EB4-0x255F00] |
| The method then releases the lock, and returns 0 when the doubleword at +32 is 0. | [OFW-4.93 lv1 a:0x255EB8] [OFW-4.93 lv1 a:0x255F04-0x255F18] [OFW-4.93 lv1 a:0x255FC4] |
| When no entry matches, the method holds the lock at +2536, and tests the open slot at +2544 and then the one at +2608 for the caller's partition. | [OFW-4.93 lv1 a:0x255FCC-0x256008] |
| For a slot whose used byte is set and whose open r5 sets `ASYNC_STATUS_SLOT_WORD_FLAG`, the method takes the doubleword at +56 of the slot and leaves 0 there. | [OFW-4.93 lv1 a:0x256060-0x256068] [OFW-4.93 lv1 a:0x2560AC-0x2560B4] [OFW-4.93 lv1 a:0x256054-0x25609C] [OFW-4.93 lv1 a:0x2560A0-0x2560D8] |
| A word other than 0 gives r3 = 0, r4 = -1 and r5 = the word. When the first slot gives no word, the method tests the second slot. | [OFW-4.93 lv1 a:0x256054-0x25609C] [OFW-4.93 lv1 a:0x2560A0-0x2560D8] |
| In every other case the method returns `ASYNC_STATUS_NONE_STATUS` and writes no slot. | [OFW-4.93 lv1 a:0x25600C-0x256028] |
| The notification write's request function stores the kind 0 at +41. | [OFW-4.93 lv1 a:0x25A808] [OFW-4.93 lv1 a:0x253A54-0x253A74] |
| The request function stores 0 at +32. | [OFW-4.93 lv1 a:0x253A48-0x253A50] |
| The completion function writes only the status at +24 and the completed byte. | [OFW-4.93 lv1 a:0x256484-0x256494] |

## The 4.93 kernel's call of `storage_get_async_status`

| Fact | Citation |
| --- | --- |
| The kernel's storage interrupt function sends hypercall 249 with r3 = -1. | [OFW-4.93 lv2_kernel a:0x80000000000ae51c-0x80000000000ae524] |
| For an r3 of 0, the kernel keeps r4 as the tag and r5 as the status, and sends the call again. | [OFW-4.93 lv2_kernel a:0x80000000000ae528-0x80000000000ae544] [OFW-4.93 lv2_kernel a:0x80000000000ae514-0x80000000000ae518] |
| For a status of 0, the kernel first looks up the tag in its own table. | [OFW-4.93 lv2_kernel a:0x80000000000ae548-0x80000000000ae564] |
| An r3 other than 0 ends the loop. | [OFW-4.93 lv2_kernel a:0x80000000000ae5cc] |

## `storage_create_region`

| Fact | Citation |
| --- | --- |
| The live table's entry of hypercall 250 is the handler. | [OFW-4.93 lv1 a:0x3090F4] |
| The handler zeroes the return slots of r4 and r5, HSPRG0 - 0x6A38 and the doubleword after it. It calls the create core with the caller's partition, r3 to r7 and the two slots' addresses. | [OFW-4.93 lv1 a:0x3091A8-0x3091D8] |
| The handler returns the core's r3 zero-extended. | [OFW-4.93 lv1 a:0x309240] |
| The create core starts at 0x251A4C. | [OFW-4.93 lv1 a:0x251A4C] |
| The core returns `CREATE_REGION_NO_DEVICE_STATUS` for a device id above 6 other than -1, and for a device whose object pointer at +3816 of the storage bus object is null. | [OFW-4.93 lv1 a:0x251A50-0x251AC0] [OFW-4.93 lv1 a:0x251B60-0x251B64] |
| For device -1, the core uses the storage bus object. | [OFW-4.93 lv1 a:0x251BD8-0x251BDC] |
| The core then asks the device's ready method, slot 6 of its virtual table. A false answer gives `CREATE_REGION_NOT_READY_STATUS`. | [OFW-4.93 lv1 a:0x251AC4-0x251AF8] |
| The core then asks lv1's policy check with `CREATE_REGION_POLICY_INDEX`, `CREATE_REGION_POLICY_COMMAND` and `CREATE_REGION_POLICY_RIGHT`. A refusal gives `CREATE_REGION_DENIED_STATUS`. | [OFW-4.93 lv1 a:0x251ADC-0x251B28] |
| The README of the capture gives the steps of the policy check. | `CONTROLLER_QUERY_CAPTURE` |
| The create method starts at 0x254A3C. | [OFW-4.93 lv1 a:0x254A3C] |
| The create method asks slot 42 of the device's virtual table whether the device takes a new region. A false answer gives `CREATE_REGION_NOT_CREATABLE_STATUS`. | [OFW-4.93 lv1 a:0x254A88-0x254AB4] |
| The method then takes the lock at +136 of the device, and stores 5 at +3456. It calls the region manager's create function with the manager at +144 of the device. | [OFW-4.93 lv1 a:0x254AB8-0x254B0C] |
| On a failure the method stores the old word at +3456 again. | [OFW-4.93 lv1 a:0x254B1C] |
| On success the method keeps the partition at +3504 and the tag at +3512. | [OFW-4.93 lv1 a:0x254B6C-0x254B74] |

## The region manager's create function

| Fact | Citation |
| --- | --- |
| The create function starts at 0x25C584. The first failure of its checks is the answer. | [OFW-4.93 lv1 a:0x25C584] |
| A start sector below `REGION_TABLE_BYTES` divided by the device's block size gives `CREATE_REGION_BAD_RANGE_STATUS`. The block size is at +3464 of the device. | [OFW-4.93 lv1 a:0x25C598-0x25C5DC] |
| A start sector at or past the size of the first region of the manager's list then gives the same status. | [OFW-4.93 lv1 a:0x25C5E0-0x25C5F8] |
| A sector count above that size less the start sector then gives the same status. | [OFW-4.93 lv1 a:0x25C600-0x25C610] |
| An r6 other than 0 then gives the same status. | [OFW-4.93 lv1 a:0x25C614-0x25C618] |
| An empty list of free region objects then gives `CREATE_REGION_NO_FREE_REGION_STATUS`. | [OFW-4.93 lv1 a:0x25C61C-0x25C66C] [OFW-4.93 lv1 a:0x25C788-0x25C78C] |
| A new region that overlaps a region of the list after the first then gives `CREATE_REGION_OVERLAP_STATUS`. The function gives the region object back to the free list. | [OFW-4.93 lv1 a:0x25C688-0x25C6D4] [OFW-4.93 lv1 a:0x25C818-0x25C8A4] |
| The overlap test counts a region that ends at the start of the other region as an overlap. | [OFW-4.93 lv1 a:0x25D434-0x25D474] |
| A region object keeps its start sector at +64 and its sector count at +72. | [OFW-4.93 lv1 a:0x25D600] [OFW-4.93 lv1 a:0x25D618] |
| The eight access entries of a region object start at +88. The new region's first entry gives the call's r7 the rights 3. | [OFW-4.93 lv1 a:0x25C6D8-0x25C6E4] [OFW-4.93 lv1 a:0x25D500-0x25D544] |

## The region table write

| Fact | Citation |
| --- | --- |
| After the checks, the function links the region into the list and builds the device's region table: at most 8 regions under the magic words 0x0FACE0FF and 0xDEADFACE. | [OFW-4.93 lv1 a:0x25AC5C-0x25AC7C] [OFW-4.93 lv1 a:0x25AE2C-0x25AE30] |
| The function writes the table to the device's first sectors through slot 41 of the device's virtual table. That write gives the request its tag. | [OFW-4.93 lv1 a:0x25AE34-0x25AE9C] |
| On success the function stores the region's index in the list in the return slot of r4. | [OFW-4.93 lv1 a:0x25C8F4-0x25C938] |

## The region managers after boot

| Fact | Citation |
| --- | --- |
| lv1's policy passes the game OS partition's call: the first record of the table's entry 4 matches the partition's `ss.laid` value and passes command 1. | `CREATE_REGION_CAPTURE` |
| Slot 42 of device 0 is the method 0x2747F4, which returns 0. | [OFW-4.93 lv1 a:0x35E668-0x35E66C] [OFW-4.93 lv1 a:0x2747F4] |
| Slot 42 of device 2 is the method 0x2718AC, which returns 0. | [OFW-4.93 lv1 a:0x35E4C0-0x35E4C4] [OFW-4.93 lv1 a:0x2718AC] |
| Slot 42 of devices 1 and 4 is the method 0x2532D0, which returns 1. | [OFW-4.93 lv1 a:0x35E838-0x35E83C] [OFW-4.93 lv1 a:0x35E148-0x35E14C] [OFW-4.93 lv1 a:0x2532D0] |
| Slot 42 of device 3 is the method 0x26D9E8, which returns 1 while the byte at +7904 is 0. | [OFW-4.93 lv1 a:0x35E318-0x35E31C] [OFW-4.93 lv1 a:0x26D9E8-0x26D9EC] |
| The byte at +7904 of device 3 is 0. | `CREATE_REGION_CAPTURE` |
| The capture gives each device's region list and its count of free region objects. | `CREATE_REGION_CAPTURE` |
| The storage bus object's region list is empty, and its block size at +3464 is 0. | `CREATE_REGION_CAPTURE` |
| The create function divides by the device's block size. | [OFW-4.93 lv1 a:0x25C5D4] |
| The create function reads the size of the first region of the manager's list. | [OFW-4.93 lv1 a:0x25C5F0] |
| For a list whose head is 0, the create function takes 0 as the first region's address. | [OFW-4.93 lv1 a:0x25C5E4-0x25C5E8] [OFW-4.93 lv1 a:0x25C7C4-0x25C7C8] |

## The 4.93 kernel's call of `storage_create_region`

| Fact | Citation |
| --- | --- |
| The kernel's `sc` for the call is at 0x80000000000AA7B0. | [OFW-4.93 lv2_kernel a:0x80000000000aa7b0] |
| The kernel passes in r3 the device id at +152 of its device object. | [OFW-4.93 lv2_kernel a:0x80000000000aa798-0x80000000000aa7ac] |
| The kernel passes in r4 to r7 the r4 to r7 of the kernel function's own caller. | [OFW-4.93 lv2_kernel a:0x80000000000aa63c-0x80000000000aa648] |
| For an r3 of 0, the kernel keeps r4 as the region id and r5 as the tag. | [OFW-4.93 lv2_kernel a:0x80000000000aa7b4-0x80000000000aa7c8] |

## `storage_get_region_acl`

| Fact | Citation |
| --- | --- |
| The live table's entry of hypercall 253 is the handler. | [OFW-4.93 lv1 a:0x308E5C] |
| The handler zeroes the return slots of r4 and r5. It calls the core with the caller's partition, r3 to r5 and the two slots' addresses. | [OFW-4.93 lv1 a:0x308EF0-0x308F28] |
| The handler returns the core's r3 zero-extended. | [OFW-4.93 lv1 a:0x308F90] |
| The core starts at 0x251650. It makes the device, ready and policy checks of the create core, in the same order and with the same statuses. | [OFW-4.93 lv1 a:0x251650] [OFW-4.93 lv1 a:0x251654-0x251748] |
| The core's policy query is `REGION_ACL_POLICY_INDEX`, `REGION_ACL_POLICY_COMMAND` and `REGION_ACL_POLICY_RIGHT`. | [OFW-4.93 lv1 a:0x2516D0-0x2516E0] |
| The method starts at 0x2538B0. It asks slot 42 of the device's virtual table, as the create method does. A false answer gives `REGION_ACL_NOT_ACCESSIBLE_STATUS`. | [OFW-4.93 lv1 a:0x2538B0] [OFW-4.93 lv1 a:0x2538EC-0x253928] |
| The method takes no lock, and calls the region manager at +144 of the device. | [OFW-4.93 lv1 a:0x253954-0x253978] |
| The manager's function starts at 0x25B54C. It refuses a region id above `REGION_ID_MAX` with `REGION_ACL_BAD_REGION_STATUS`. | [OFW-4.93 lv1 a:0x25B54C] [OFW-4.93 lv1 a:0x25B54C-0x25B560] |
| The function then walks its region list that number of links from the head. A list that ends after the head gives `REGION_ACL_NO_ENTRY_STATUS`. | [OFW-4.93 lv1 a:0x25B564-0x25B5A0] |
| The function does not check the head for zero. For region 0 it loads the region object from +24 of the head, and for the other regions it loads the next link from +8 of the head. | [OFW-4.93 lv1 a:0x25B564-0x25B5A0] |
| A load of 0 gives `REGION_ACL_NO_ENTRY_STATUS`. | [OFW-4.93 lv1 a:0x25B564-0x25B5A0] |
| For a list whose head is 0, the function loads from the address 24 for region 0, and from the address 8 for each other region. | [OFW-4.93 lv1 a:0x25B564-0x25B598] |
| lv1 holds 0 at the addresses 8 and 24. | `REGION_ACL_CAPTURE`, file `empty_list.tsv` |
| The function does not pass the caller's partition on. | [OFW-4.93 lv1 a:0x25B564-0x25B5A0] |
| The entry function starts at 0x25D478. It refuses an entry index above `ACCESS_ENTRIES` - 1, and an entry whose used byte is 0, with `REGION_ACL_NO_ENTRY_STATUS`. | [OFW-4.93 lv1 a:0x25D478] [OFW-4.93 lv1 a:0x25D478-0x25D4B8] |
| Otherwise the entry function stores the entry's `ss.laid` value in the return slot of r4 and its rights in the return slot of r5, and returns 0. | [OFW-4.93 lv1 a:0x25D478-0x25D4B8] |
| A region object holds `ACCESS_ENTRIES` access entries of 24 bytes from +88. | [OFW-4.93 lv1 a:0x25D478-0x25D4AC] |
| An entry holds its `ss.laid` value at +0, its rights at +8 and its used byte at +16. | [OFW-4.93 lv1 a:0x25D478-0x25D4AC] |
| On device 3, lv1's list holds a region at sector 8 at index 1, which the game OS partition's repository nodes do not give. | `REGION_ACL_CAPTURE` |

## The 4.93 kernel's call of `storage_get_region_acl`

| Fact | Citation |
| --- | --- |
| The kernel's `sc` for the call is at 0x80000000000A80C8. | [OFW-4.93 lv2_kernel a:0x80000000000a80c8] |
| The kernel passes in r3 the device id at +152 of its device object, and in r4 and r5 the r4 and r5 of the kernel function's own caller. | [OFW-4.93 lv2_kernel a:0x80000000000a80b8-0x80000000000a80c4] |
| For an r3 of 0, the kernel stores r4 and r5 at the addresses in its caller's r6 and r7. | [OFW-4.93 lv2_kernel a:0x80000000000a80e8-0x80000000000a80f0] |

## `storage_set_region_acl`

| Fact | Citation |
| --- | --- |
| The live table's entry of hypercall 252 is the handler. | [OFW-4.93 lv1 a:0x308D08] |
| The handler calls the core with the caller's partition, r3 to r6 and the address of the return slot of r4, HSPRG0 - 0x6A38. | [OFW-4.93 lv1 a:0x308DA0-0x308DCC] |
| The handler returns the core's r3 zero-extended. | [OFW-4.93 lv1 a:0x308E38] |
| The vector's entry zeroes the return slots. | [OFW-4.93 lv1 a:0x0C08] |
| The core starts at 0x2517B4. It makes the device, ready and policy checks of the create core, in the same order and with the same statuses. | [OFW-4.93 lv1 a:0x2517B4] [OFW-4.93 lv1 a:0x2517B8-0x2518AC] |
| The core's policy query is `SET_REGION_ACL_POLICY_INDEX`, `SET_REGION_ACL_POLICY_COMMAND` and `SET_REGION_ACL_POLICY_RIGHT`. | [OFW-4.93 lv1 a:0x251834-0x251844] |
| The method starts at 0x2540DC. It asks slot 42 of the device's virtual table, as the create method does. A false answer gives `SET_REGION_ACL_NOT_ACCESSIBLE_STATUS`. | [OFW-4.93 lv1 a:0x2540DC] [OFW-4.93 lv1 a:0x254118-0x254150] |
| The method takes no lock. It stores 5 at +3456 of the device and calls the set function of the region manager at +144. | [OFW-4.93 lv1 a:0x254180-0x254190] |
| On a failure the method stores the old word at +3456 again. | [OFW-4.93 lv1 a:0x2541A8] |
| On success the method keeps the partition at +3504 and the tag at +3512. | [OFW-4.93 lv1 a:0x2541D8-0x2541E4] |

## The region manager's set function

| Fact | Citation |
| --- | --- |
| The set function starts at 0x25B3E0. The first failure of its checks is the answer. | [OFW-4.93 lv1 a:0x25B3E0] |
| A region id outside `SET_REGION_IDS` gives `SET_REGION_ACL_BAD_REGION_STATUS`. | [OFW-4.93 lv1 a:0x25B3F0-0x25B41C] |
| The function then walks its region list that number of links from the head. A list that ends first, or a link with no region object, gives `SET_REGION_ACL_NO_REGION_STATUS`. | [OFW-4.93 lv1 a:0x25B420-0x25B478] |
| Rights of 0 remove an entry: the remove function at 0x25D548 clears the first used entry that names the `ss.laid` value. | [OFW-4.93 lv1 a:0x25D548] |
| A removal with no such entry gives `SET_REGION_ACL_NO_ENTRY_STATUS`. | [OFW-4.93 lv1 a:0x25D548-0x25D598] |
| Other rights set an entry: the set function at 0x25D4BC gives the new rights to the first used entry that names the `ss.laid` value. | [OFW-4.93 lv1 a:0x25D4BC] [OFW-4.93 lv1 a:0x25D4BC-0x25D4FC] |
| With no such entry, the set function marks the first unused entry used, with the value and the rights. No unused entry gives `SET_REGION_ACL_NO_FREE_ENTRY_STATUS`. | [OFW-4.93 lv1 a:0x25D500-0x25D544] |
| lv1 compares all 64 bits of the region id, the `ss.laid` value and the rights. | [OFW-4.93 lv1 a:0x25B3F8] [OFW-4.93 lv1 a:0x25B47C] [OFW-4.93 lv1 a:0x25D4E0] |
| After a change of an entry, the function writes the device's region table with the write of `storage_create_region`. The write puts its request's tag in the return slot of r4. | [OFW-4.93 lv1 a:0x25B490-0x25B4C0] [OFW-4.93 lv1 a:0x25B500-0x25B514] |

## The 4.93 kernel's call of `storage_set_region_acl`

| Fact | Citation |
| --- | --- |
| The kernel's `sc` for the call is at 0x80000000000AD2A4. | [OFW-4.93 lv2_kernel a:0x80000000000ad2a4] |
| The kernel passes in r3 the device id at +152 of its device object. | [OFW-4.93 lv2_kernel a:0x80000000000ad290-0x80000000000ad2a0] |
| The kernel passes in r4 to r6 the r4 to r6 of the kernel function's own caller. | [OFW-4.93 lv2_kernel a:0x80000000000ad144-0x80000000000ad14c] |
| For an r3 of 0, the kernel keeps r4 as the tag. | [OFW-4.93 lv2_kernel a:0x80000000000ad2a8-0x80000000000ad2b4] |

## `storage_delete_region`

| Fact | Citation |
| --- | --- |
| The live table's entry of hypercall 251 is the handler. | [OFW-4.93 lv1 a:0x308FB4] |
| The handler zeroes the return slot of r4, HSPRG0 - 0x6A38. It calls the core with the caller's partition, r3, r4 and the slot's address. | [OFW-4.93 lv1 a:0x309040-0x30906C] |
| The handler returns the core's r3 zero-extended. | [OFW-4.93 lv1 a:0x3090D4] |
| The core starts at 0x251918. It makes the device, ready and policy checks of the create core, in the same order and with the same statuses. | [OFW-4.93 lv1 a:0x251918] [OFW-4.93 lv1 a:0x25191C-0x2519C4] [OFW-4.93 lv1 a:0x2519EC-0x2519F0] |
| The core's policy query is `DELETE_REGION_POLICY_INDEX`, `DELETE_REGION_POLICY_COMMAND` and `DELETE_REGION_POLICY_RIGHT`. | [OFW-4.93 lv1 a:0x251988-0x251998] |
| The method starts at 0x254920. It asks slot 42 of the device's virtual table, as the create method does. A false answer gives `DELETE_REGION_NOT_ACCESSIBLE_STATUS`. | [OFW-4.93 lv1 a:0x254920] [OFW-4.93 lv1 a:0x254958-0x254978] |
| The method takes the lock at +136 of the device and stores 5 at +3456. It calls the delete function of the region manager at +144. | [OFW-4.93 lv1 a:0x25497C-0x2549C0] |
| On a failure the method stores the old word at +3456 again. | [OFW-4.93 lv1 a:0x2549D0] |
| On success the method keeps the partition at +3504 and the tag at +3512. | [OFW-4.93 lv1 a:0x254A10-0x254A18] |

## The region manager's delete function

| Fact | Citation |
| --- | --- |
| The delete function starts at 0x25CA88. The first failure of its checks is the answer. | [OFW-4.93 lv1 a:0x25CA88] |
| A region id above `DELETE_REGION_ID_MAX` gives `DELETE_REGION_BAD_REGION_STATUS`. | [OFW-4.93 lv1 a:0x25CA8C-0x25CAB8] |
| Region 0 makes no other check. The function unlinks each region after the first, or after the second when the manager's word at +16 is not 0. | [OFW-4.93 lv1 a:0x25CEE4-0x25CF34] |
| For another region id, the function walks its region list that number of links from the head. A list that ends first, or a link with no region object, gives `DELETE_REGION_NO_REGION_STATUS`. | [OFW-4.93 lv1 a:0x25CAD4-0x25CAF4] [OFW-4.93 lv1 a:0x25CCCC-0x25CCD0] |
| The protection word is at +3976 of the storage bus object. The function reaches the bus object at +128 of the device, and the device at +8 of the manager. | [OFW-4.93 lv1 a:0x25CAF8-0x25CB08] |
| When the word is `PROTECTION_ON`, a region whose entry 0 holds rights other than -1 with `PROTECTED_RIGHT` set gives `DELETE_REGION_PROTECTED_STATUS`. | [OFW-4.93 lv1 a:0x25CD00-0x25CD1C] |
| The rights of entry 0 are at +96 of the region object. | [OFW-4.93 lv1 a:0x25CD00-0x25CD1C] |
| After the checks, the function unlinks the region. | [OFW-4.93 lv1 a:0x25CB0C-0x25CB98] |
| The function then writes the device's region table with the write of `storage_create_region`. The write puts its request's tag in the return slot of r4. | [OFW-4.93 lv1 a:0x25CBA0-0x25CBB4] |
| When the write succeeds, the function gives each unlinked region object back to the free list. | [OFW-4.93 lv1 a:0x25CC30-0x25CC74] |
| When the write fails, the function links each region into the list again. | [OFW-4.93 lv1 a:0x25CD20-0x25CD24] |
| After boot, the protection word is `PROTECTION_ON`. | `DELETE_REGION_CAPTURE`, file `bus.tsv` |

## The 4.93 kernel's call of `storage_delete_region`

| Fact | Citation |
| --- | --- |
| The kernel's `sc` for the call is at 0x80000000000AAFE0. | [OFW-4.93 lv2_kernel a:0x80000000000aafe0] |
| The kernel passes in r3 the device id at +152 of its device object. | [OFW-4.93 lv2_kernel a:0x80000000000aafd4-0x80000000000aafdc] |
| The kernel passes in r4 the r4 of the kernel function's own caller. | [OFW-4.93 lv2_kernel a:0x80000000000aae94] |
| For an r3 of 0, the kernel keeps r4 as the tag. | [OFW-4.93 lv2_kernel a:0x80000000000aafe4-0x80000000000aaff0] |

## The registration

| Fact | Citation |
| --- | --- |
| The read method of the notification device calls the registration 0x2524A4 for a game OS record before it reports a device. | [OFW-4.93 lv1 a:0x259540-0x25955C] |
| lv1's device-ready event calls the registration for each game OS record before it completes a waiting read. | [OFW-4.93 lv1 a:0x258F80-0x258F94] [OFW-4.93 lv1 a:0x259004-0x259040] |
| The registration first calls a one-time initializer, which writes the placeholder nodes. | [OFW-4.93 lv1 a:0x25201C-0x2523AC] |
| The registration then writes the nodes of the device. | [OFW-4.93 lv1 a:0x2524A4-0x2526E4] |
| Each node write overwrites the node, or makes it when lpar 1's repository holds no node of the key. | [OFW-4.93 lv1 a:0x237BDC-0x237C54] |
| The capture shows placeholder nodes for each device id from 0 to 6. | `REGISTRATION_CAPTURE` |
| Both writers call the entry 0x2380B8 for the bus nodes. The entry moves the bus id, the type and `num_dev` into place with v2 = 0, and then branches to the writer. | [OFW-4.93 lv1 a:0x2380B8-0x2380C4] [OFW-4.93 lv1 a:0x237E8C-0x2380B4] |
