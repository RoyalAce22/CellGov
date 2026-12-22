# The network device hypercalls

The facts of the network device hypercalls and of the interrupt event
port calls: `net_set_interrupt_status_indicator`,
`connect_interrupt_event_receive_port`,
`disconnect_interrupt_event_receive_port`, `net_control` and
`net_set_interrupt_mask`. The facts come from the 4.93 `lv1.self` and
the 4.93 LV2 kernel, decrypted offline and read with
`cellgov dev disasm`, and from captures of the reference console. The
repository holds no byte of either image. The ABI facts are in
`cellgov_ps3_abi::lv1::network`, and the handlers are in the network
group of `cellgov_lv1`.

## `net_set_interrupt_status_indicator`

| Fact | Citation |
| --- | --- |
| The 4.93 row of `STATUS_INDICATOR_HANDLERS` holds the handler's address. | [OFW-4.93 lv1 a:0x308204] |
| The handler keeps r3 to r6. | [OFW-4.93 lv1 a:0x308218] [OFW-4.93 lv1 a:0x308234-0x30823C] |
| The handler checks the bus range (`STATUS_INDICATOR_BUS_MAX`), the bus id (`STATUS_INDICATOR_BUS`), the device id (`STATUS_INDICATOR_DEVICE`), the state word, r6, the address in r5 and a set indicator, in this order. The first failure is the answer. | [OFW-4.93 lv1 a:0x30829C-0x3082B0] [OFW-4.93 lv1 a:0x3082F4-0x308308] [OFW-4.93 lv1 a:0x3083CC-0x3083E0] [OFW-4.93 lv1 a:0x3083FC-0x308414] [OFW-4.93 lv1 a:0x308470-0x308478] [OFW-4.93 lv1 a:0x30848C-0x3084AC] |
| An r6 other than 0 gets `STATUS_INDICATOR_R6_R3`. | [OFW-4.93 lv1 a:0x3083CC-0x3083E0] |
| The handler returns the r3 that it builds in r31, and writes no return slot. | [OFW-4.93 lv1 a:0x3083A8] |
| The vector's entry zeroes the return slots. | [OFW-4.93 lv1 a:0x0C08] |

## The state word

| Fact | Citation |
| --- | --- |
| For device 0 of bus 1, the handler takes the lock at +40 of a global object and reads the object at +16 of it. | [OFW-4.93 lv1 a:0x3082B4-0x3082F0] |
| A state word at +8 of that object other than 2 gives `STATUS_INDICATOR_WRONG_STATE_R3`. | [OFW-4.93 lv1 a:0x3082F4-0x308308] |
| The handler loads the global object from the TOC slot at r2 - 1848. | [OFW-4.93 lv1 a:0x3082B4] [OFW-4.93 lv1 a:0x359900] |
| The open function of `open_device` loads the global object from the TOC slot at r2 - 26632. | [OFW-4.93 lv1 a:0x237660] [OFW-4.93 lv1 a:0x353830] |
| The TOC slots at r2 - 1848 and r2 - 26632 hold the same address. | [OFW-4.93 lv1 a:0x359900] [OFW-4.93 lv1 a:0x353830] |
| After the device's open entry returns 0, the open function runs its hook with the global object and the object at +16 of it. | [OFW-4.93 lv1 a:0x237794-0x2377A0] |
| Each path of the open hook that does not fail reaches the function at 0x23E174. | [OFW-4.93 lv1 a:0x23E174] [OFW-4.93 lv1 a:0x23E34C-0x23E3AC] |
| The function at 0x23E174 sets the state word to 2 when its setup succeeds. | [OFW-4.93 lv1 a:0x23E1BC-0x23E1D4] |
| When the open hook fails, the open function closes the device and returns the hook's status. | [OFW-4.93 lv1 a:0x2377B4-0x2377D8] |

## The teardown and the reopen

| Fact | Citation |
| --- | --- |
| The teardown of `close_device` stores 0 in the mask at +32, -1 in the indicator at +48 and `TORN_DOWN_STATE_WORD` in the state word of the object at +16. | [OFW-4.93 lv1 a:0x23E048-0x23E060] [OFW-4.93 lv1 a:0x23E0F8-0x23E108] |
| The teardown destroys only the object at +24 of the object at +16. | [OFW-4.93 lv1 a:0x23E024-0x23E044] |
| The close hook reads the doubleword at +16 of the global object and writes no field of the global object. | [OFW-4.93 lv1 a:0x23E240-0x23E2F4] |
| The open hook refuses only the state word 2. | [OFW-4.93 lv1 a:0x23E33C-0x23E348] |
| For any other state word, the open hook reaches the setup. | [OFW-4.93 lv1 a:0x23E34C-0x23E370] |
| The setup stores a new object at +24 and the state word 2. | [OFW-4.93 lv1 a:0x23E1C8-0x23E1D4] [OFW-4.93 lv1 a:0x23E1F4] |
| The setup's callee keeps the object at +16 only as a pointer in the new object. | [OFW-4.93 lv1 a:0x242874] |
| On one path the open hook first calls the function at 0x2482BC. | [OFW-4.93 lv1 a:0x2482BC] |
| The function at 0x2482BC reads only r3, the object that the doubleword at 0x368328 points to. | [OFW-4.93 lv1 a:0x23E3A0-0x23E3A8] [OFW-4.93 lv1 a:0x353D20-0x353D24] |
| The global object is at the doubleword 0x3682B0. | [OFW-4.93 lv1 a:0x353EF8-0x353EFC] |

## The indicator address

| Fact | Citation |
| --- | --- |
| The handler looks up the memory region that holds r5 with the function at 0x2CE74C. | [OFW-4.93 lv1 a:0x2CE74C] [OFW-4.93 lv1 a:0x30841C-0x308458] |
| The handler checks the region's class at +72 against the TOC slot at r2 - 1816. | [OFW-4.93 lv1 a:0x30845C-0x30846C] |
| The TOC slot at r2 - 1816 holds the same class as the slot that `configure_irq_state_bitmap` checks. | [OFW-4.93 lv1 a:0x359920] [OFW-4.93 lv1 a:0x3584B0] |
| The handler checks that the region holds a page object at +176. | [OFW-4.93 lv1 a:0x308470-0x308478] |
| The handler takes the real address from the page object's page array. | [OFW-4.93 lv1 a:0x30847C-0x308498] |

## The registration

| Fact | Citation |
| --- | --- |
| The device's doubleword at +48 holds the indicator's real address, and -1 when no indicator is set. | [OFW-4.93 lv1 a:0x30848C-0x30849C] |
| A call that passes every check keeps the region at +56 and the real address at +48 of the device. | [OFW-4.93 lv1 a:0x3084E0-0x3084FC] |
| The call adds 1 to the region's count at +192. | [OFW-4.93 lv1 a:0x308570-0x308574] [OFW-4.93 lv1 a:0x2DDE8C-0x2DDE94] |
| The call returns 0. | [OFW-4.93 lv1 a:0x308588] |
| The handler writes no byte at the indicator. | [OFW-4.93 lv1 a:0x3084E0-0x3084FC] [OFW-4.93 lv1 a:0x308588] |

## The 4.93 kernel's call of `net_set_interrupt_status_indicator`

| Fact | Citation |
| --- | --- |
| The kernel's `sc` for the call is at 0x80000000000A34F4. | [OFW-4.93 lv2_kernel a:0x80000000000A34F4] |
| The kernel passes the bus id and the device id at +16 and +8 of its device record in r3 and r4, and 0 in r6. | [OFW-4.93 lv2_kernel a:0x80000000000A34E0-0x80000000000A34F0] |
| The kernel function at 0x800000000007014C gives a logical partition address. | [OFW-4.93 lv2_kernel a:0x800000000007014C] |
| The kernel passes in r5 the logical partition address of the record's doubleword at +80. | [OFW-4.93 lv2_kernel a:0x80000000000A3480-0x80000000000A3494] |
| For an r3 other than 0, the kernel closes the device with `close_device` and returns the r3 to its caller. | [OFW-4.93 lv2_kernel a:0x80000000000A34F8-0x80000000000A3504] [OFW-4.93 lv2_kernel a:0x80000000000A3570-0x80000000000A35A0] |

## `connect_interrupt_event_receive_port`

| Fact | Citation |
| --- | --- |
| The 4.93 row of `INTERRUPT_PORT_HANDLERS` holds the handler's address. | [OFW-4.93 lv1 a:0x305CF0] |
| The handler keeps r3 to r6. | [OFW-4.93 lv1 a:0x305D04] [OFW-4.93 lv1 a:0x305D20-0x305D28] |
| The handler refuses a bus id above `STATUS_INDICATOR_BUS_MAX` with `INTERRUPT_PORT_BUS_RANGE_R3`. | [OFW-4.93 lv1 a:0x305D88-0x305D8C] [OFW-4.93 lv1 a:0x305E40-0x305E50] |
| The connect function starts at 0x236924. | [OFW-4.93 lv1 a:0x236924] |
| The handler calls the connect function with the caller's partition and r3 to r6. | [OFW-4.93 lv1 a:0x305D90-0x305DB0] |
| The handler returns the connect function's r3, and writes no return slot. | [OFW-4.93 lv1 a:0x305DB4] [OFW-4.93 lv1 a:0x305E1C] |
| The vector's entry zeroes the return slots. | [OFW-4.93 lv1 a:0x0C08] |
| For device 0 of bus 1, the connect function first runs the access check. The first failure of its steps is the answer. | [OFW-4.93 lv1 a:0x2363E0] [OFW-4.93 lv1 a:0x236964-0x23696C] |
| The connect function then looks up the device. | [OFW-4.93 lv1 a:0x236970-0x236980] |
| For bus 1, the device lookup is the lookup of the access check. | [OFW-4.93 lv1 a:0x236648-0x236658] |
| An r6 other than 0 then gets `INTERRUPT_PORT_R6_R3`. | [OFW-4.93 lv1 a:0x236A0C-0x236A18] [OFW-4.93 lv1 a:0x236AB4-0x236AE0] |
| The connect function then reads the network device's state word under the lock at +40 of the global object. | [OFW-4.93 lv1 a:0x236A1C-0x236A68] |
| A state word other than 2 gives -6, sign-extended. | [OFW-4.93 lv1 a:0x236A5C] [OFW-4.93 lv1 a:0x236A6C-0x236AB0] |
| The port connect function starts at 0x245F2C. | [OFW-4.93 lv1 a:0x245F2C] |
| The connect function then calls the port connect function with the connection object from the TOC slot at r2 - 26624 and r5. | [OFW-4.93 lv1 a:0x236BB4-0x236BC0] [OFW-4.93 lv1 a:0x353838] |
| A -6 from the port connect function gives `INTERRUPT_PORT_NO_PORT_R3`. | [OFW-4.93 lv1 a:0x236BC4-0x236BC8] [OFW-4.93 lv1 a:0x236BEC-0x236BF8] |
| A -9 from the port connect function gives `INTERRUPT_PORT_BUSY_R3`. | [OFW-4.93 lv1 a:0x236BCC-0x236BE4] |
| A 0 from the port connect function gives 0. | [OFW-4.93 lv1 a:0x236BD0-0x236BD4] |

## The access check

| Fact | Citation |
| --- | --- |
| The access check starts at 0x2363E0 and returns a status and a mark. | [OFW-4.93 lv1 a:0x2363E0] |
| For a mark other than 0, the connect function sets bit (mark - 1) of the high word of the zero-extended status. | [OFW-4.93 lv1 a:0x236AFC-0x236B1C] |
| Bus 0 gets -6 with the mark 1. | [OFW-4.93 lv1 a:0x2363F0-0x236428] |
| For bus 1, the check looks up the device with the mark 0. | [OFW-4.93 lv1 a:0x23648C-0x2364B4] |
| A device that the lookup does not find gets -6 with the mark 2. | [OFW-4.93 lv1 a:0x23648C-0x2364B4] [OFW-4.93 lv1 a:0x236464-0x236474] |
| The check then calls the device's entries at +40 and +48. | [OFW-4.93 lv1 a:0x2364B8-0x236530] |
| When either entry returns 0, the check returns `LV1_WRONG_STATE`. | [OFW-4.93 lv1 a:0x236534-0x236538] |
| When both entries return a value other than 0, the check returns 0. | [OFW-4.93 lv1 a:0x236560] |
| Device 0's entry at +40 returns the device's open flag at +108. | [OFW-4.93 lv1 a:0x35C8A0-0x35C8A4] [OFW-4.93 lv1 a:0x32D498-0x32D49C] [OFW-4.93 lv1 a:0x227D58] |
| Device 0's entry at +48 returns 1 when the flag is set and the caller's partition holds the device open. | [OFW-4.93 lv1 a:0x35C8A8-0x35C8AC] [OFW-4.93 lv1 a:0x32D510-0x32D514] [OFW-4.93 lv1 a:0x228120-0x228144] |

## The port connect function

| Fact | Citation |
| --- | --- |
| The port connect function holds the connection's lock at +8. | [OFW-4.93 lv1 a:0x245F34-0x245F84] |
| The function first tests the connection's port at +32, and returns `LV1_BUSY` when the port holds a reference. | [OFW-4.93 lv1 a:0x245F88-0x245FB0] |
| The reference function adds 4 to the word at +8 of an object. Bits 2 to 31 of that word count the object's references. | [OFW-4.93 lv1 a:0x2BED58-0x2BED6C] |
| The function then looks up r5 in the calling partition's object table at +88. | [OFW-4.93 lv1 a:0x245FFC-0x24610C] |
| An id that names no object of the port class gets `LV1_NO_ENTRY`. | [OFW-4.93 lv1 a:0x246114-0x246120] [OFW-4.93 lv1 a:0x354000] [OFW-4.93 lv1 a:0x246124-0x246174] |
| A port whose byte at +148 is 0 gets `LV1_NO_ENTRY`. | [OFW-4.93 lv1 a:0x2461D8-0x24623C] [OFW-4.93 lv1 a:0x246124-0x246174] |
| The function then links the port to the connection, which keeps the port at +32. | [OFW-4.93 lv1 a:0x246140-0x246150] [OFW-4.93 lv1 a:0x2BEDD4] |
| For a port with a reference, the function then allocates an 88-byte object, puts it on the port's list at +104 and keeps it at +40 of the connection. | [OFW-4.93 lv1 a:0x246154-0x24616C] [OFW-4.93 lv1 a:0x24626C-0x246304] |
| The function then returns 0. | [OFW-4.93 lv1 a:0x24626C-0x246304] |
| An allocation failure gives `LV1_RESOURCE_SHORTAGE`. | [OFW-4.93 lv1 a:0x246308-0x246310] |
| `construct_event_receive_port` takes a reference on each port that it puts in the object table. | [OFW-4.93 lv1 a:0x2E2608-0x2E2618] |

## The 4.93 kernel's call of `connect_interrupt_event_receive_port`

| Fact | Citation |
| --- | --- |
| The kernel's `sc` for the call is at 0x80000000000A2930. | [OFW-4.93 lv2_kernel a:0x80000000000A2930] |
| The kernel passes the bus id and the device id at +16 and +8 of its device record in r3 and r4, and 0 in r6. | [OFW-4.93 lv2_kernel a:0x80000000000A291C-0x80000000000A292C] |
| The kernel passes in r5 the port id at +72 of the record, which `construct_event_receive_port` gave it. | [OFW-4.93 lv2_kernel a:0x80000000000A28E0-0x80000000000A28FC] |
| The kernel's function returns 0 whatever r3 the call gets. | [OFW-4.93 lv2_kernel a:0x80000000000A2934-0x80000000000A2948] |

## The storage bus's interrupt port

| Fact | Citation |
| --- | --- |
| For bus 4, the access check sets the mark 0 and finds the device as the device lookup does. | [OFW-4.93 lv1 a:0x236448-0x236450] [OFW-4.93 lv1 a:0x2364E8-0x236508] [OFW-4.93 lv1 a:0x236554-0x23655C] |
| For device -1 of bus 4, the access check finds the storage bus object. | [OFW-4.93 lv1 a:0x236448-0x236450] [OFW-4.93 lv1 a:0x2364E8-0x236508] [OFW-4.93 lv1 a:0x236554-0x23655C] |
| A bus 4 device id above 6, other than -1, finds no device and gets `STORAGE_PORT_NO_DEVICE_R3`. | [OFW-4.93 lv1 a:0x236448-0x236450] [OFW-4.93 lv1 a:0x2364E8-0x236508] [OFW-4.93 lv1 a:0x236554-0x23655C] |
| The check then calls the method at +48 of the device's method table with the caller's partition. A method that returns 0 gives `STORAGE_PORT_NOT_OPEN_R3`. | [OFW-4.93 lv1 a:0x23650C-0x236530] |
| The storage bus object's method at +48 holds the lock at +2536. | [OFW-4.93 lv1 a:0x35DD60-0x35DD64] [OFW-4.93 lv1 a:0x338778-0x33877C] |
| The method returns 1 when a used slot of the object holds the caller's partition. | [OFW-4.93 lv1 a:0x25477C-0x2547FC] |
| For bus 4, the device lookup finds the device that the access check found. | [OFW-4.93 lv1 a:0x236970-0x236980] [OFW-4.93 lv1 a:0x2365E0-0x23661C] |
| For bus 4, an r6 other than 0 gets `STORAGE_PORT_R6_R3`. | [OFW-4.93 lv1 a:0x23698C-0x236998] |
| The storage connect starts at 0x255254. | [OFW-4.93 lv1 a:0x255254] |
| The connect function then calls the storage connect with the device and r5. | [OFW-4.93 lv1 a:0x23699C-0x2369BC] |
| A -6 from the storage connect gives `STORAGE_PORT_NO_PORT_R3`, and a -9 gives `STORAGE_PORT_BUSY_R3`. | [OFW-4.93 lv1 a:0x2369C0-0x2369C4] [OFW-4.93 lv1 a:0x236BA0-0x236BAC] [OFW-4.93 lv1 a:0x2369C8-0x2369D0] [OFW-4.93 lv1 a:0x236B8C-0x236B98] |
| The connect function returns any other status of the storage connect zero-extended. | [OFW-4.93 lv1 a:0x2369CC-0x2369F4] |
| The 4.93 kernel's port setup passes the bus id 4 and the device id -1 of its interrupt object in r3 and r4. | [OFW-4.93 lv2_kernel a:0x80000000000964B8-0x80000000000964CC] |
| The port setup passes in r5 the port id that `construct_event_receive_port` gave it, and the interrupt id 0 in r6. | [OFW-4.93 lv2_kernel a:0x80000000000964B8-0x80000000000964CC] |
| The port setup continues only when r3 is 0. | [OFW-4.93 lv2_kernel a:0x80000000000964D0-0x80000000000964DC] |
| After the boot, the port with that id is at +16 of slot 1's handle. | `STORAGE_PORT_CAPTURE` |
| After the boot, slot 1 of the storage bus object is used, with the game OS partition. | `STORAGE_BUS_OPEN_CAPTURE` |

## A storage device's interrupt port

| Fact | Citation |
| --- | --- |
| For a device id up to 6, the access check takes the device object at +3816 + 8 x id of the storage bus object. | [OFW-4.93 lv1 a:0x2364E8-0x236500] |
| A null device object gets `STORAGE_PORT_NO_DEVICE_R3`. | [OFW-4.93 lv1 a:0x236504-0x236508] |
| The check then calls the method at +48 of the device object's method table with the caller's partition. | [OFW-4.93 lv1 a:0x23650C-0x236530] |
| The entry at +48 of device 0's method table, 0x35E518, holds the descriptor 0x338778. | [OFW-4.93 lv1 a:0x35E548-0x35E54C] |
| The entry at +48 of device 1's method table, 0x35E6E8, holds the descriptor 0x338778. | [OFW-4.93 lv1 a:0x35E718-0x35E71C] |
| The entry at +48 of device 2's method table, 0x35E370, holds the descriptor 0x338778. | [OFW-4.93 lv1 a:0x35E3A0-0x35E3A4] |
| The entry at +48 of device 3's method table, 0x35E1C8, holds the descriptor 0x338778. | [OFW-4.93 lv1 a:0x35E1F8-0x35E1FC] |
| The entry at +48 of device 4's method table, 0x35DFF8, holds the descriptor 0x338778. | [OFW-4.93 lv1 a:0x35E028-0x35E02C] |
| The descriptor 0x338778 is the method of the storage bus object. | [OFW-4.93 lv1 a:0x35DD60-0x35DD64] [OFW-4.93 lv1 a:0x338778-0x33877C] |
| On the console, the method tables of the five devices of the 4.93 bus table match these reads. | `STORAGE_DEVICE_OPEN_CAPTURE` |
| The method returns 1 when a used slot of the device object holds the caller's partition. | [OFW-4.93 lv1 a:0x25477C-0x2547FC] |
| The connect function gives the device object and r5 to the storage connect. | [OFW-4.93 lv1 a:0x23699C-0x2369BC] |
| The 4.93 kernel's device object makes an interrupt object with the type 2, the interrupt id 0, its bus id and its device id. | [OFW-4.93 lv2_kernel a:0x80000000000AC154-0x80000000000AC164] |
| The interrupt object keeps the type, the interrupt id, the bus id and the device id at +16, +24, +80 and +88. | [OFW-4.93 lv2_kernel a:0x8000000000096334-0x8000000000096350] |
| The port setup passes the bus id in r3, the device id in r4, the port id in r5 and the interrupt id in r6. | [OFW-4.93 lv2_kernel a:0x80000000000964B8-0x80000000000964CC] |
| After the boot, a port is in the game OS slot of each of the five devices. | `STORAGE_DEVICE_PORT_CAPTURE` |
| Each port's id is the id that `construct_event_receive_port` gave the kernel's call for that device. | `STORAGE_DEVICE_PORT_CAPTURE` |

## The storage connect

| Fact | Citation |
| --- | --- |
| The storage connect holds the lock at +2536 of the device object. | [OFW-4.93 lv1 a:0x255280-0x2552A4] |
| The storage connect first looks up r5 in the calling partition's object table at +88. | [OFW-4.93 lv1 a:0x2552A8-0x2553B8] |
| The port class is the word that the TOC slot r2 - 23160 holds, 0x329310. | [OFW-4.93 lv1 a:0x3545C0-0x3545C4] |
| A free id gets -6. | [OFW-4.93 lv1 a:0x255300-0x255314] [OFW-4.93 lv1 a:0x2C9DB4-0x2C9E40] [OFW-4.93 lv1 a:0x2553B8-0x2553D0] |
| An empty slot or an object of another class gets -6. | [OFW-4.93 lv1 a:0x2553B8-0x2553D0] |
| A port whose byte at +148 is 0 then gets -6. | [OFW-4.93 lv1 a:0x2554B8-0x2554E4] |
| The storage connect then tests again the flag that is 1 only when the lookup gave a null object. | [OFW-4.93 lv1 a:0x255460-0x25547C] [OFW-4.93 lv1 a:0x2554E8-0x2554EC] |
| The lookup finds an id in each segment of the table. | [OFW-4.93 lv1 a:0x255348-0x2553B4] |
| Segment 0 holds the ids below 1 << the table's word at +32. | [OFW-4.93 lv1 a:0x255348-0x255370] |
| The storage connect then takes slot 0 when slot 0 is used and holds the caller's partition. Otherwise it takes slot 1 under the same test. Otherwise it returns -6. | [OFW-4.93 lv1 a:0x2554F0-0x25551C] [OFW-4.93 lv1 a:0x2555F8-0x255608] |
| The slot's handle is at +2568 + 64 x slot of the device object. | [OFW-4.93 lv1 a:0x255520-0x255548] |
| When the handle holds a port with a reference, the storage connect then returns -9. | [OFW-4.93 lv1 a:0x255520-0x255548] |
| When the handle holds a port, the storage connect then calls the function at 0x2BEF4C with that port and the handle. | [OFW-4.93 lv1 a:0x2BEF4C] |
| The storage connect then gives the new port and the handle to the link function. | [OFW-4.93 lv1 a:0x25554C-0x255570] |
| The link function keeps the port at +16 of the handle. | [OFW-4.93 lv1 a:0x2BEDD4] |
| The storage connect then allocates an 88-byte object, puts it on the port's list at +104 and keeps it at +2592 + 64 x slot. | [OFW-4.93 lv1 a:0x255574-0x2555F4] |
| The storage connect returns 0, also when the allocation fails. | [OFW-4.93 lv1 a:0x255574-0x2555F4] |

## `disconnect_interrupt_event_receive_port`

| Fact | Citation |
| --- | --- |
| The 4.93 row of `DISCONNECT_PORT_HANDLERS` holds the handler's address. | [OFW-4.93 lv1 a:0x305B8C] |
| The handler keeps r3 to r6. | [OFW-4.93 lv1 a:0x305BA0] [OFW-4.93 lv1 a:0x305BBC-0x305BC4] |
| The handler refuses a bus id above `STATUS_INDICATOR_BUS_MAX` with `DISCONNECT_PORT_BUS_RANGE_R3`. | [OFW-4.93 lv1 a:0x305C24-0x305C28] [OFW-4.93 lv1 a:0x305CDC-0x305CEC] |
| The disconnect function starts at 0x236664. | [OFW-4.93 lv1 a:0x236664] |
| The handler calls the disconnect function with the caller's partition and r3 to r6. | [OFW-4.93 lv1 a:0x305C2C-0x305C4C] |
| The handler returns the disconnect function's r3, and writes no return slot. | [OFW-4.93 lv1 a:0x305C50] [OFW-4.93 lv1 a:0x305CB8] |
| The vector's entry zeroes the return slots. | [OFW-4.93 lv1 a:0x0C08] |
| The disconnect function first runs the access check of the connect function with the same inputs, and marks its status in the same way. | [OFW-4.93 lv1 a:0x2366A4-0x2366AC] [OFW-4.93 lv1 a:0x236888-0x2368A8] |
| The disconnect function then looks up the device. For bus 1 and bus 4 this is the lookup of the access check. | [OFW-4.93 lv1 a:0x2366B0-0x2366C4] |
| For device 0 of bus 1, an r6 other than 0 then gets `DISCONNECT_PORT_INTERRUPT_R3`. | [OFW-4.93 lv1 a:0x236750-0x236754] [OFW-4.93 lv1 a:0x236854-0x236884] |
| For device 0 of bus 1, the function then reads the network device's state word under the lock at +40 of the global object. | [OFW-4.93 lv1 a:0x236758-0x23679C] |
| A state word other than 2 gives -6, zero-extended. | [OFW-4.93 lv1 a:0x2367A0-0x2367AC] |
| The port disconnect function starts at 0x245BD8. | [OFW-4.93 lv1 a:0x245BD8] |
| For device 0 of bus 1, the function then calls the port disconnect function with the connection object of the connect function and r5. | [OFW-4.93 lv1 a:0x2368D8-0x2368E4] |
| A -6 from the port disconnect function gives `DISCONNECT_PORT_NO_PORT_R3`. | [OFW-4.93 lv1 a:0x2368E8-0x236900] |
| A 0 from the port disconnect function gives 0. | [OFW-4.93 lv1 a:0x2368EC] |
| For bus 4, an r6 other than 0 gets `DISCONNECT_PORT_INTERRUPT_R3`. | [OFW-4.93 lv1 a:0x2366D8-0x2366DC] |
| For bus 4, the function takes the device object: the storage bus object for device -1, or the object at +3816 + 8 x id of the storage bus object for a device id up to 6. | [OFW-4.93 lv1 a:0x2366E0-0x2366F8] [OFW-4.93 lv1 a:0x236734-0x236744] |
| The storage disconnect starts at 0x2556E0. | [OFW-4.93 lv1 a:0x2556E0] |
| For bus 4, the function calls the storage disconnect with the device object and r5. | [OFW-4.93 lv1 a:0x2366FC-0x236700] |
| A -6 from the storage disconnect gives `DISCONNECT_PORT_NO_PORT_R3`. | [OFW-4.93 lv1 a:0x236704-0x23670C] [OFW-4.93 lv1 a:0x236820-0x236850] |
| Any other status of the storage disconnect returns zero-extended. | [OFW-4.93 lv1 a:0x236708] |

## The port disconnect function

| Fact | Citation |
| --- | --- |
| The port disconnect function holds the connection's lock at +8. | [OFW-4.93 lv1 a:0x245BE0-0x245C34] |
| The function first looks up r5 in the calling partition's object table at +88. | [OFW-4.93 lv1 a:0x245C38-0x245D4C] |
| An id that names no object of the port class gets -6. | [OFW-4.93 lv1 a:0x245D50-0x245D60] |
| A port whose byte at +148 is 0 then gets -6. | [OFW-4.93 lv1 a:0x245E44-0x245E70] |
| A port other than the connection's port at +32 with a reference then gets -6. | [OFW-4.93 lv1 a:0x245E74-0x245E94] [OFW-4.93 lv1 a:0x245EC4-0x245EC8] |
| The function then unlinks the port from the connection, releases the port's list node, clears +40, +48 and +72 of the connection, and returns 0. | [OFW-4.93 lv1 a:0x245E98-0x245EA0] [OFW-4.93 lv1 a:0x2457CC-0x24584C] |

## The storage disconnect

| Fact | Citation |
| --- | --- |
| The storage disconnect holds the lock at +2536 of the device object. | [OFW-4.93 lv1 a:0x255718-0x25573C] |
| The storage disconnect first looks up r5 in the calling partition's object table. An id that names no object of the port class gets -6. | [OFW-4.93 lv1 a:0x255740-0x255868] |
| A port whose byte at +148 is 0 then gets -6. | [OFW-4.93 lv1 a:0x25595C-0x255988] |
| The storage disconnect then takes the slot that holds the caller's partition, as the storage connect does. A partition with no slot gets -6. | [OFW-4.93 lv1 a:0x255994-0x2559C0] [OFW-4.93 lv1 a:0x255A58-0x255A68] |
| A port other than the port with a reference at +16 of the slot's handle then gets -6. | [OFW-4.93 lv1 a:0x2559C4-0x2559F0] |
| The storage disconnect then unlinks the port from the handle, releases the port's list node, clears +2592 + 64 x slot of the device object, and returns 0. | [OFW-4.93 lv1 a:0x2559F4-0x255A04] [OFW-4.93 lv1 a:0x255AB8-0x255AC8] |

## The 4.93 kernel's call of `disconnect_interrupt_event_receive_port`

| Fact | Citation |
| --- | --- |
| The kernel's interrupt teardown sends the call for an interrupt object of type 2. | [OFW-4.93 lv2_kernel a:0x8000000000096378-0x8000000000096388] |
| The teardown passes the bus id and the device id at +80 and +88 of the object in r3 and r4. | [OFW-4.93 lv2_kernel a:0x80000000000963B4-0x80000000000963C8] |
| The teardown passes in r5 the port id that its second argument points to, and in r6 the interrupt id at +24 of the object. | [OFW-4.93 lv2_kernel a:0x80000000000963B4-0x80000000000963C8] |
| The teardown then sends `destruct_event_receive_port` for that port id, whatever r3 the call gets. | [OFW-4.93 lv2_kernel a:0x80000000000963CC-0x80000000000963D4] |

## `net_control`

| Fact | Citation |
| --- | --- |
| The 4.93 row of `NET_CONTROL_HANDLERS` holds the handler's address. | [OFW-4.93 lv1 a:0x307D2C] |
| The handler keeps r3 to r8. | [OFW-4.93 lv1 a:0x307D40] [OFW-4.93 lv1 a:0x307D64-0x307D74] |
| The handler checks the bus range (`NET_CONTROL_BUS_MAX`), the bus id (`NET_CONTROL_BUS`), the device id (`NET_CONTROL_DEVICE`), the state word, the request code and the device's flag byte, in this order. The first failure is the answer. | [OFW-4.93 lv1 a:0x307DD4-0x307DE8] [OFW-4.93 lv1 a:0x307E2C-0x307E40] [OFW-4.93 lv1 a:0x307F20-0x307F48] [OFW-4.93 lv1 a:0x307F4C-0x307F78] [OFW-4.93 lv1 a:0x245108-0x245118] |
| For device 0 of bus 1, the handler takes the lock at +40 of the network device's global object and reads the object at +16 of it. | [OFW-4.93 lv1 a:0x307DEC-0x307E28] |
| The handler loads the global object from the TOC slot at r2 - 1848. | [OFW-4.93 lv1 a:0x307DEC] |
| A state word at +8 of the object at +16 other than 2 gets `NET_CONTROL_WRONG_STATE_R3`. | [OFW-4.93 lv1 a:0x307E2C-0x307E40] |
| The request function starts at 0x245108. | [OFW-4.93 lv1 a:0x245108] |
| The handler passes the request function the object of the TOC slot at r2 - 1824, the object at +16 of the global object, the request code and r6 to r8. | [OFW-4.93 lv1 a:0x307F4C-0x307F78] |
| The handler passes the request function the return slots of r4 and r5, HSPRG0 - 0x6A38 and HSPRG0 - 0x6A30. | [OFW-4.93 lv1 a:0x307F4C-0x307F78] |
| The handler returns the low word of the request function's status, zero-extended. | [OFW-4.93 lv1 a:0x307F7C] [OFW-4.93 lv1 a:0x307EE0] |
| The handler writes no return slot itself, and the vector's entry zeroes the return slots. | [OFW-4.93 lv1 a:0x0C08] |

## The request function

| Fact | Citation |
| --- | --- |
| The request function reads the byte at +0 of the device's object. A byte of 0 gets `NET_CONTROL_NOT_IMPLEMENTED_R3`. | [OFW-4.93 lv1 a:0x245108-0x245118] |
| For a byte other than 0, the function branches to the request switch. | [OFW-4.93 lv1 a:0x24511C] |
| The switch zeroes its two outputs. | [OFW-4.93 lv1 a:0x244ACC-0x244AD0] |
| The switch stores its two outputs in the return slots of r4 and r5. | [OFW-4.93 lv1 a:0x244C28-0x244C34] |
| On the console, the byte at +0 is 1 and the state word is 2. | `NET_CONTROL_CAPTURE` |

## Request 1, the MAC address

| Fact | Citation |
| --- | --- |
| The switch sends request `NET_CONTROL_GET_MAC_ADDRESS` to its case. | [OFW-4.93 lv1 a:0x244A84] [OFW-4.93 lv1 a:0x244ADC-0x244AE0] [OFW-4.93 lv1 a:0x244B58-0x244B64] [OFW-4.93 lv1 a:0x244C9C-0x244CA0] |
| The case puts the doubleword at +16 of the device's object in the first output. | [OFW-4.93 lv1 a:0x244F9C-0x244FA4] |
| The case leaves 0 in the second output and returns 0. | [OFW-4.93 lv1 a:0x244FA0] [OFW-4.93 lv1 a:0x244C2C] |
| Linux sends request 1 and shifts r4 left by 16 bits to take the six bytes of the MAC address. | Linux `drivers/net/ethernet/toshiba/ps3_gelic_net.c`, `gelic_net_setup_netdev` |

## The 4.93 kernel's call of `net_control` request 1

| Fact | Citation |
| --- | --- |
| The kernel's `sc` for the call is at 0x80000000000A369C. | [OFW-4.93 lv2_kernel a:0x80000000000A369C] |
| The kernel passes the bus id and the device id at +16 and +8 of its device record in r3 and r4, 1 in r5, and 0 in r6 to r8. | [OFW-4.93 lv2_kernel a:0x80000000000A3680-0x80000000000A3698] |
| For an r3 other than 0 or an r4 of 0, the kernel's function returns 0x80010005. | [OFW-4.93 lv2_kernel a:0x80000000000A36A0-0x80000000000A36D8] |
| For an r3 of 0 and an r4 other than 0, the kernel's function keeps r4 at +56 of the record. | [OFW-4.93 lv2_kernel a:0x80000000000A36A0-0x80000000000A36D8] |

## Request 4, the VLAN id

| Fact | Citation |
| --- | --- |
| The switch sends request `NET_CONTROL_GET_VLAN_ID` to its case at 0x244DD8. | [OFW-4.93 lv1 a:0x244ADC-0x244AE0] [OFW-4.93 lv1 a:0x244B58-0x244B74] |
| The case loads the network device's global object from the TOC slot at r2 - 24896. | [OFW-4.93 lv1 a:0x244DD8-0x244DDC] |
| The TOC slot at r2 - 24896 holds 0x3682B0, the address that the slot at r2 - 1848 holds. | [OFW-4.93 lv1 a:0x353EF8-0x353EFC] [OFW-4.93 lv1 a:0x359900] |
| When bit 63 of the doubleword at +32 of the global object is set, the case returns `LV1_NO_ENTRY`. | [OFW-4.93 lv1 a:0x244DE0-0x244DEC] [OFW-4.93 lv1 a:0x245014-0x245018] |
| The case fails a selector in r6 above `NET_CONTROL_VLAN_SELECTOR_MAX`, unsigned, with `LV1_ILLEGAL_PARAMETER_VALUE`. | [OFW-4.93 lv1 a:0x244DF0-0x244DF4] [OFW-4.93 lv1 a:0x244B24] |
| The case branches through the table at 0x244E14 by r6. | [OFW-4.93 lv1 a:0x244DF8-0x244E10] [OFW-4.93 lv1 a:0x353F78-0x353F7C] |
| The case reads no input other than r6. | [OFW-4.93 lv1 a:0x244DD8-0x244DDC] [OFW-4.93 lv1 a:0x244DF8-0x244E10] |
| A case that gives an id stores it in the first output, leaves 0 in the second, and returns 0. | [OFW-4.93 lv1 a:0x244C28-0x244C34] |
| A case that fails goes to the switch's exit and stores no output. | [OFW-4.93 lv1 a:0x244B28-0x244B54] |
| The handler keeps the low word of the case's status. | [OFW-4.93 lv1 a:0x307F7C] |
| On the console, the doubleword at +32 and the byte at +28 of the global object hold `CONSOLE_VLAN_FIELDS`. | `NET_CONTROL_VLAN_FIELDS_CAPTURE` |

## The 4.93 kernel's calls of `net_control` request 4

| Fact | Citation |
| --- | --- |
| The kernel's `sc` for the call is at 0x80000000000A2868. | [OFW-4.93 lv2_kernel a:0x80000000000A2868] |
| The kernel passes the bus id and the device id at +16 and +8 of its device record in r3 and r4, 4 in r5, the function's second argument (the selector) in r6, and 0 in r7 and r8. | [OFW-4.93 lv2_kernel a:0x80000000000A2844-0x80000000000A2864] |
| For an r3 of 0, the kernel's function keeps the low halfword of r4 and returns 0. For another r3 it returns 0x80010005. | [OFW-4.93 lv2_kernel a:0x80000000000A286C-0x80000000000A2890] |
| The kernel first calls the function with the selector 1. | [OFW-4.93 lv2_kernel a:0x80000000000A384C-0x80000000000A385C] |
| When the first call fails, the kernel skips the other calls. | [OFW-4.93 lv2_kernel a:0x80000000000A3860-0x80000000000A386C] |
| When the first call succeeds, the kernel calls the function with the selectors 16 to 20 and then 1 to 5. It stops at the first call that fails. | [OFW-4.93 lv2_kernel a:0x80000000000A38F0-0x80000000000A3A54] |

## `net_set_interrupt_mask`

| Fact | Citation |
| --- | --- |
| The 4.93 row of `INTERRUPT_MASK_HANDLERS` holds the handler's address. | [OFW-4.93 lv1 a:0x307FE0] |
| The handler keeps r3 to r6. | [OFW-4.93 lv1 a:0x307FEC] [OFW-4.93 lv1 a:0x308000-0x30800C] |
| The handler checks the bus range (`INTERRUPT_MASK_BUS_MAX`), the bus id (`INTERRUPT_MASK_BUS`), the device id (`INTERRUPT_MASK_DEVICE`), the state word and r6, in this order. The first failure is the answer. | [OFW-4.93 lv1 a:0x308070-0x308084] [OFW-4.93 lv1 a:0x3080C8-0x3080DC] [OFW-4.93 lv1 a:0x308198-0x3081AC] |
| For device 0 of bus 1, the handler takes the lock at +40 of the network device's global object and reads the object at +16 of it. | [OFW-4.93 lv1 a:0x308088-0x3080C4] |
| The handler loads the global object from the TOC slot at r2 - 1848. | [OFW-4.93 lv1 a:0x308088] |
| A state word at +8 of the object at +16 other than 2 gets `INTERRUPT_MASK_WRONG_STATE_R3`. | [OFW-4.93 lv1 a:0x3080C8-0x3080DC] |
| A call that passes every check stores r5 at +32 of the object at +16. | [OFW-4.93 lv1 a:0x3081CC] |
| The call then returns 0. | [OFW-4.93 lv1 a:0x3081C8] [OFW-4.93 lv1 a:0x30817C] |
| The handler writes no return slot, and the vector's entry zeroes the return slots. | [OFW-4.93 lv1 a:0x0C08] |

## The 4.93 kernel's calls of `net_set_interrupt_mask`

| Fact | Citation |
| --- | --- |
| The kernel has six calls. Each passes the bus id and the device id at +16 and +8 of its device record in r3 and r4, and 0 in r6. | [OFW-4.93 lv2_kernel a:0x80000000000A319C] [OFW-4.93 lv2_kernel a:0x80000000000A3784] [OFW-4.93 lv2_kernel a:0x80000000000A37A4] [OFW-4.93 lv2_kernel a:0x80000000000A4A04] [OFW-4.93 lv2_kernel a:0x80000000000A568C] [OFW-4.93 lv2_kernel a:0x80000000000A7FF0] |
| The kernel ignores the r3 that each call gets. | [OFW-4.93 lv2_kernel a:0x80000000000A319C] [OFW-4.93 lv2_kernel a:0x80000000000A3784] [OFW-4.93 lv2_kernel a:0x80000000000A37A4] [OFW-4.93 lv2_kernel a:0x80000000000A4A04] [OFW-4.93 lv2_kernel a:0x80000000000A568C] [OFW-4.93 lv2_kernel a:0x80000000000A7FF0] |
| One call passes 0 in r5. | [OFW-4.93 lv2_kernel a:0x80000000000A319C] [OFW-4.93 lv2_kernel a:0x80000000000A3160-0x80000000000A3198] |
| Two calls pass in r5 the record's doubleword at +64 with more bits set. | [OFW-4.93 lv2_kernel a:0x80000000000A3784] [OFW-4.93 lv2_kernel a:0x80000000000A37A4] [OFW-4.93 lv2_kernel a:0x80000000000A3764-0x80000000000A37A0] |
| One call passes in r5 the doubleword at +64 with bits set from r12. | [OFW-4.93 lv2_kernel a:0x80000000000A4A04] [OFW-4.93 lv2_kernel a:0x80000000000A49B8-0x80000000000A4A00] |
| One call passes in r5 the doubleword at +64 OR 0x1002000000006000. | [OFW-4.93 lv2_kernel a:0x80000000000A568C] [OFW-4.93 lv2_kernel a:0x80000000000A565C-0x80000000000A5688] |
| One call passes in r5 the doubleword at +64 OR 0xC0000000. | [OFW-4.93 lv2_kernel a:0x80000000000A7FF0] [OFW-4.93 lv2_kernel a:0x80000000000A7FCC-0x80000000000A7FEC] |
| Each call that sets bits stores r5 back at +64 of the record before its `sc`. | [OFW-4.93 lv2_kernel a:0x80000000000A3764-0x80000000000A37A0] [OFW-4.93 lv2_kernel a:0x80000000000A49B8-0x80000000000A4A00] [OFW-4.93 lv2_kernel a:0x80000000000A565C-0x80000000000A5688] [OFW-4.93 lv2_kernel a:0x80000000000A7FCC-0x80000000000A7FEC] |
