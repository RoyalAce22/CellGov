# The interrupt hypercalls

The facts of the interrupt hypercalls of `cellgov_lv1`: the interrupt
state bitmaps, the event receive ports, the irq outlets, the plugs,
`end_of_interrupt_ext`, `did_update_interrupt_mask`, `pause`,
`send_event_locally` and the partition's object table. Their ABI facts
are in `cellgov_ps3_abi::lv1`. They come from the decrypted 4.93
`lv1.self` and 4.93 LV2 kernel, read with `cellgov dev disasm`, from
captures of the reference console, from Linux and from the Cell
documents. One section covers one hypercall or one lv1 function. The
connect of an event receive port to a device is on
[network.md](network.md), and the irq outlets of a logical SPE are on
[spe.md](spe.md). [../README.md](../README.md) gives the form of a
page.

## `construct_io_irq_outlet`

| Fact | Citation |
| --- | --- |
| The handler binds the outlet to the interrupt id. | [OFW-4.93 lv1 a:0x2C0760-0x2C0778] |
| lv1's io irq table holds the outlet of an interrupt id in its entry at +40 + 24 x id. | [OFW-4.93 lv1 a:0x2C03F8-0x2C0424] |
| The bind fails while the entry holds an outlet whose word at +8, shifted right by 2, is not 0. | [OFW-4.93 lv1 a:0x2C03F8-0x2C0424] |
| On the console, the word at +8 of each bound outlet is 4. | `IO_IRQ_OUTLET_CAPTURE` |
| Whether the bind fails also depends on a second word of the io irq table. | [OFW-4.93 lv1 a:0x2C0428-0x2C0438] |
| lv1 loads its io irq table from one global word. | [OFW-4.93 lv1 a:0x2C06AC-0x2C06B8] |
| When the bind fails, the handler returns `IO_IRQ_OUTLET_BUSY_R3`. | [OFW-4.93 lv1 a:0x2C0770-0x2C0778] [OFW-4.93 lv1 a:0x2C0940-0x2C0950] |
| The object constructor takes the outlet's id from the partition's free-id bitmap. | [OFW-4.93 lv1 a:0x2CA3DC-0x2CA3EC] |

## `destruct_io_irq_outlet`

| Fact | Citation |
| --- | --- |
| The handler checks the word at +136 of the object against the word of the TOC slot at r2 - 10536. | [OFW-4.93 lv1 a:0x2BFF54-0x2BFF60] |
| The outlet constructor of a logical SPE gives the port constructor the word of the TOC slot at r2 - 4472, and the port constructor stores it at +136 of the outlet. | [OFW-4.93 lv1 a:0x2FF94C] [OFW-4.93 lv1 a:0x2DF664] |
| The word of the TOC slot at r2 - 4472 is not the word of the TOC slot at r2 - 10536. | [OFW-4.93 lv1 a:0x358EC0-0x358EC7] [OFW-4.93 lv1 a:0x357714] |
| The word of the TOC slot at r2 - 6032 is not the word of the TOC slot at r2 - 10536. | [OFW-4.93 lv1 a:0x3588A8] [OFW-4.93 lv1 a:0x357710] |

## The event function

| Fact | Citation |
| --- | --- |
| The event function starts at 0x2DF808. | [OFW-4.93 lv1 a:0x2DF808] |
| The event function returns at once while the object's pending byte is set. | [OFW-4.93 lv1 a:0x2DF864-0x2DF86C] |
| The event function then sets the pending byte. | [OFW-4.93 lv1 a:0x2DF87C] |
| For a connected object, the event function then raises the plug's bit in the shadow of the plug's thread. | [OFW-4.93 lv1 a:0x2DF8BC-0x2DF8C8] |

## The raise function

| Fact | Citation |
| --- | --- |
| The raise function starts at 0x2C65B8. | [OFW-4.93 lv1 a:0x2C65B8] |
| The raise function changes nothing for a bit that the shadow holds. | [OFW-4.93 lv1 a:0x2C65F8-0x2C661C] |
| The raise function then sets the bit in the shadow, and stores the shadow doubleword in the thread's bitmap. | [OFW-4.93 lv1 a:0x2C6620-0x2C6634] |
| For a paused thread, the raise function ANDs the bit with the mask doubleword. | [OFW-4.93 lv1 a:0x2C6628] [OFW-4.93 lv1 a:0x2C6680-0x2C6690] |
| A nonzero result clears the pause flag and runs the wake list. | [OFW-4.93 lv1 a:0x2C6694-0x2C66DC] |
| For a thread other than the caller, the raise function sends the thread an interprocessor interrupt. | [OFW-4.93 lv1 a:0x2C663C-0x2C6650] [OFW-4.93 lv1 a:0x2C6720-0x2C672C] |

## The clear function

| Fact | Citation |
| --- | --- |
| The clear function starts at 0x2C3794. | [OFW-4.93 lv1 a:0x2C3794] |
| The clear function clears the plug's bit in the shadow. | [OFW-4.93 lv1 a:0x2C37C0-0x2C37D4] |
| The clear function then stores the shadow doubleword through +1728 of the thread's context. | [OFW-4.93 lv1 a:0x2C37D8] |

## The test of the shadow against the mask

| Fact | Citation |
| --- | --- |
| lv1's return tests the thread's status shadow against its mask. | [OFW-4.93 lv1 a:0x0FC4-0x1010] |
| The pause step tests the thread's status shadow against its mask. | [OFW-4.93 lv1 a:0x2C6930-0x2C695C] |
| The wake check tests the thread's status shadow against its mask. | [OFW-4.93 lv1 a:0x2C6B40-0x2C6B70] |

## `construct_event_receive_port`

| Fact | Citation |
| --- | --- |
| The 4.93 row of `EVENT_RECEIVE_PORT_HANDLERS` holds the address of the `construct_event_receive_port` handler. | [OFW-4.93 lv1 a:0x2EF424] |
| The handler reads no input register. | [OFW-4.93 lv1 a:0x2EF424] |
| The handler gives the function at 0x2E24E8 the address of the return slot of r4, HSPRG0 - 0x6A38. | [OFW-4.93 lv1 a:0x2E24E8] [OFW-4.93 lv1 a:0x2EF4A0-0x2EF4AC] |
| The handler returns the r3 of that function. | [OFW-4.93 lv1 a:0x2EF518] |
| The function allocates a 168-byte object. | [OFW-4.93 lv1 a:0x2E250C-0x2E2530] |
| The function then constructs the object as a port with the calling partition. | [OFW-4.93 lv1 a:0x2E2540] |
| The function then puts the port in the slot of the partition's object table that the port id names. | [OFW-4.93 lv1 a:0x2E2610-0x2E2618] |
| The function then stores the port id in the return slot of r4, and returns 0. | [OFW-4.93 lv1 a:0x2E2628-0x2E2634] |
| The handler writes no other return slot, and the vector's entry zeroes the return slots. | [OFW-4.93 lv1 a:0x0C08] |
| The function returns `LV1_RESOURCE_SHORTAGE`, zero-extended, when the allocation fails or the constructor returns a status other than 0. | [OFW-4.93 lv1 a:0x2E2668-0x2E2684] |

## The port id

| Fact | Citation |
| --- | --- |
| The port constructor at 0x2DF60C calls the object constructor at 0x2CC64C with the partition. | [OFW-4.93 lv1 a:0x2DF60C] [OFW-4.93 lv1 a:0x2CC64C] [OFW-4.93 lv1 a:0x2DF644] |
| The object constructor gives the table's allocator at 0x2CA258 the address of +72. | [OFW-4.93 lv1 a:0x2CA258] [OFW-4.93 lv1 a:0x2CC6DC-0x2CC6EC] |
| The allocator takes the first free id of the table. | [OFW-4.93 lv1 a:0x2CA3DC-0x2CA42C] |

## The port fields

| Fact | Citation |
| --- | --- |
| The port constructor stores the partition at +120. | [OFW-4.93 lv1 a:0x2DF670] |
| The port constructor stores 0 at +128, the port's connection. | [OFW-4.93 lv1 a:0x2DF688] |
| The port constructor stores 0 at +144, the bit number of the connected plug. | [OFW-4.93 lv1 a:0x2DF678] |
| The port constructor sets the byte at +148 to 1 when the object constructor succeeds. | [OFW-4.93 lv1 a:0x2DF668-0x2DF694] |
| The port constructor stores 0 in the pending byte at +149. | [OFW-4.93 lv1 a:0x2DF67C] |

## The reads of a port by later calls

| Fact | Citation |
| --- | --- |
| `connect_irq_plug_ext` looks up its r6 in the object table and checks the object's class word at +48. A failed lookup returns `LV1_NO_ENTRY` with r6 marked. | [OFW-4.93 lv1 a:0x2EA16C-0x2EA1A8] |
| `send_event_locally` gives its r3 to the send function at 0x2E269C. | [OFW-4.93 lv1 a:0x2E269C] [OFW-4.93 lv1 a:0x2EF5B4] |
| The send function looks up r3 in the object table, and checks the class word at +48 and the word at +136. | [OFW-4.93 lv1 a:0x2E27CC-0x2E27F8] |
| The event function at 0x2DF808 needs the byte at +148 set, and sets the pending byte. | [OFW-4.93 lv1 a:0x2DF808] [OFW-4.93 lv1 a:0x2DF850-0x2DF87C] |
| For a port with a connection, the event function gives the bit number at +144 to the raise function at 0x2C65B8. | [OFW-4.93 lv1 a:0x2C65B8] [OFW-4.93 lv1 a:0x2DF8BC-0x2DF8C8] |

## `destruct_event_receive_port`

| Fact | Citation |
| --- | --- |
| The 4.93 row of `EVENT_RECEIVE_PORT_HANDLERS` holds the address of the `destruct_event_receive_port` handler. | [OFW-4.93 lv1 a:0x2EF31C] |
| The handler gives r3 to the function at 0x2E214C, and returns the r3 of that function. | [OFW-4.93 lv1 a:0x2E214C] [OFW-4.93 lv1 a:0x2EF39C-0x2EF3A0] |
| The handler writes no return slot, and the vector's entry zeroes the return slots. | [OFW-4.93 lv1 a:0x0C08] |
| The function looks up r3 in the partition's object table. | [OFW-4.93 lv1 a:0x2E2174-0x2E2274] |
| Each failed check of the lookup returns `EVENT_PORT_DESTRUCT_NO_ENTRY_R3`. | [OFW-4.93 lv1 a:0x2E22A0-0x2E22AC] |
| An id past the table's last id fails the lookup. | [OFW-4.93 lv1 a:0x2E21AC-0x2E21BC] |
| A free id fails the lookup. | [OFW-4.93 lv1 a:0x2E21C0-0x2E21D4] |
| A cleared slot fails the lookup. | [OFW-4.93 lv1 a:0x2E2274-0x2E227C] |
| An object whose class word at +48 is not the class in the TOC slot at r2 - 7888 fails the lookup. | [OFW-4.93 lv1 a:0x2E2280-0x2E228C] |
| An object whose doubleword at +136 is not the word in the TOC slot at r2 - 7896 fails the lookup. | [OFW-4.93 lv1 a:0x2E2290-0x2E229C] |
| The TOC slot at r2 - 7896 holds 0x3298D2. | [OFW-4.93 lv1 a:0x358164] |
| The irq outlet of a device interrupt holds 0x3298C4 at +136. | [OFW-4.93 lv1 a:0x357714] |
| The irq outlet of the virtual UART holds 0x329918 at +136. | [OFW-4.93 lv1 a:0x3588AC] |
| An irq outlet of a logical SPE holds 0x329AB2 at +136. | [OFW-4.93 lv1 a:0x2FF94C] [OFW-4.93 lv1 a:0x358EC0-0x358EC7] |
| A port whose byte at +148 is 0 fails the lookup. The function reads the byte under the port's lock at +88. | [OFW-4.93 lv1 a:0x2E2324-0x2E2388] |
| The function then calls the destroy function at 0x2DFECC. | [OFW-4.93 lv1 a:0x2DFECC] [OFW-4.93 lv1 a:0x2E2394-0x2E2398] |
| A status other than 0 from the destroy function gives `EVENT_PORT_DESTRUCT_NO_ENTRY_R3` for 0x96095A03, and 0xFFFF8000 for any other status. | [OFW-4.93 lv1 a:0x2E239C-0x2E23C0] |
| The lookup releases the lock at +88 before the call of the destroy function. | [OFW-4.93 lv1 a:0x2E236C-0x2E2380] |
| The destroy function reads the byte at +148 again. | [OFW-4.93 lv1 a:0x2DFF28-0x2DFF38] |
| After the destroy function, the function walks the list at +152. | [OFW-4.93 lv1 a:0x2E23E0-0x2E24E4] |
| The walk unlinks and releases each entry whose link at +48 has its low bit set, and calls no method of that entry. | [OFW-4.93 lv1 a:0x2E2404-0x2E2448] [OFW-4.93 lv1 a:0x2E249C-0x2E24D8] |
| The walk calls a method of each other entry with the port. | [OFW-4.93 lv1 a:0x2E2454-0x2E2478] |
| The function then returns 0. | [OFW-4.93 lv1 a:0x2E2440] |
| The function of `construct_event_receive_port` stores 0 at +152. | [OFW-4.93 lv1 a:0x2E2508] [OFW-4.93 lv1 a:0x2E2548] |

## The destroy function of a port

| Fact | Citation |
| --- | --- |
| The destroy function calls a method of each entry of the list at +112. | [OFW-4.93 lv1 a:0x2DFF3C-0x2DFF90] |
| For a port with a connection at +128, the destroy function then clears the plug's bit, as `disconnect_irq_plug_ext` does, and stores 0 in the plug's slot and at +128. | [OFW-4.93 lv1 a:0x2DFF94-0x2E001C] |
| The destroy function then clears +148 and the slot of the object table that the id names, and releases the table's reference to the port. | [OFW-4.93 lv1 a:0x2E003C-0x2E00F0] |

## The connection of a destroyed port

| Fact | Citation |
| --- | --- |
| `connect_interrupt_event_receive_port` puts its entry on the port's list at +104. | [OFW-4.93 lv1 a:0x2462D0-0x2462E8] |
| `disconnect_interrupt_event_receive_port` removes that entry. | [OFW-4.93 lv1 a:0x2457EC-0x245820] |
| The connection's link function keeps the port without a reference. | [OFW-4.93 lv1 a:0x2BED8C-0x2BEDF4] |
| The connect and disconnect calls on the connection test bits 2 to 31 of the word at +8 of the port. | [OFW-4.93 lv1 a:0x245FA0-0x245FB0] [OFW-4.93 lv1 a:0x2457BC-0x2457C8] |
| The function that adds a reference to an object adds 4 to the word at +8 of the object, which is 1 in bits 2 to 31. | [OFW-4.93 lv1 a:0x2BED58-0x2BED6C] |

## The 4.93 kernel's calls of `construct_event_receive_port`

| Fact | Citation |
| --- | --- |
| Thread 0 runs the kernel's subsystem init before its call A. | [OFW-4.93 lv2_kernel a:0x80000000002656bc] [OFW-4.93 lv2_kernel a:0x80000000002657a8-0x80000000002657ac] |
| On the console, the start calls of thread 1 take their ids before the start calls of thread 0. | `lv2_event_port_ids` |
| Only thread 0 calls the kernel's setup of its boot logical SPE, after its call C. | [OFW-4.93 lv2_kernel a:0x80000000002658d8] [OFW-4.93 lv2_kernel a:0x8000000000265960] |
| The kernel stores the id of the call in the create function of that SPE at +88 of the SPE object. | [OFW-4.93 lv2_kernel a:0x800000000004f21c-0x800000000004f224] |
| On the console, +88 of the SPE object holds the id of that call. | `LOGICAL_SPE_OBJECT_CAPTURE` |
| Each thread's start gives the thread's record to a function that makes one more call. | [OFW-4.93 lv2_kernel a:0x8000000000265920-0x8000000000265928] |
| Thread 0 makes that call after the setup of its boot logical SPE. | [OFW-4.93 lv2_kernel a:0x80000000002659c0] |
| The kernel stores the id of that call at +0x38 of the thread's record. | [OFW-4.93 lv2_kernel a:0x8000000000027d44] |
| On the console, +0x38 of each record holds the id of that call. | `RECORD_PORT_CAPTURE` |
| The success path of the network driver's `net_set_interrupt_status_indicator` calls the function that makes the device's interrupt port. | [OFW-4.93 lv2_kernel a:0x80000000000a3548] |
| That function gives the port id to `connect_interrupt_event_receive_port`. | [OFW-4.93 lv2_kernel a:0x80000000000a291c-0x80000000000a2930] |
| On the console, lv1 holds the port that it connects to the network device's interrupt. | `NETWORK_PORT_CAPTURE` |
| After the storage bus open, the storage bus function registers an interrupt object of type 2 for the storage bus. | [OFW-4.93 lv2_kernel a:0x80000000000ae140-0x80000000000ae170] |
| The kernel's port setup sends `construct_event_receive_port` for that object, then gives the port id to `connect_interrupt_event_receive_port`. | [OFW-4.93 lv2_kernel a:0x8000000000096490-0x80000000000964cc] |
| The port of the storage bus takes the lowest free id, the id after the network device's port. | [OFW-4.93 lv1 a:0x2CA258] `STORAGE_PORT_CAPTURE` |
| The kernel's device object sets up an interrupt object of type 2 for a device that it opens. | [OFW-4.93 lv2_kernel a:0x80000000000ac158-0x80000000000ac164] [OFW-4.93 lv2_kernel a:0x80000000000ac1ec] |
| One other kernel function registers an interrupt object with its caller's type. | [OFW-4.93 lv2_kernel a:0x8000000000094580-0x80000000000945bc] |
| The kernel's device object registers its interrupt object only after `open_device` of its device returns 0. | [OFW-4.93 lv2_kernel a:0x80000000000ac120-0x80000000000ac12c] |
| On the console, lv1 connects a port to each of the five storage devices, and the ids ascend with the device number. | `STORAGE_DEVICE_PORT_CAPTURE` |

## `send_event_locally`

| Fact | Citation |
| --- | --- |
| The 4.93 row of `SEND_EVENT_HANDLERS` holds the handler's address. | [OFW-4.93 lv1 a:0x2EF530] |
| The handler reads one input, r3. | [OFW-4.93 lv1 a:0x2EF530] |
| The handler gives r3 to the send function at 0x2E269C, and returns the r3 of that function. | [OFW-4.93 lv1 a:0x2E269C] [OFW-4.93 lv1 a:0x2EF5B0-0x2EF5B4] [OFW-4.93 lv1 a:0x2EF620] |
| The handler writes no return slot, and the vector's entry zeroes the return slots. | [OFW-4.93 lv1 a:0x0C08] |
| The send function looks up r3 in the partition's object table. | [OFW-4.93 lv1 a:0x2E26BC-0x2E27C8] |
| An object whose class word at +48 is not the class in the TOC slot at r2 - 7888 fails the lookup. | [OFW-4.93 lv1 a:0x2E27CC-0x2E27D8] |
| The TOC slot at r2 - 7888 holds the class that the port constructor gives its objects, from the slot at r2 - 8032. | [OFW-4.93 lv1 a:0x358168] [OFW-4.93 lv1 a:0x3580D8] |
| An object whose doubleword at +136 is not the word in the TOC slot at r2 - 7896 fails the lookup. | [OFW-4.93 lv1 a:0x2E27DC-0x2E27E8] |
| The function of `construct_event_receive_port` gives that word to the port constructor, which stores it at +136. | [OFW-4.93 lv1 a:0x2E2538] [OFW-4.93 lv1 a:0x2DF664] |
| A port whose byte at +148 is 0 fails the lookup. The function reads the byte under the port's lock at +88. | [OFW-4.93 lv1 a:0x2E2868-0x2E28CC] |
| The SPE constructor gives the object constructor the class in the TOC slot at r2 - 5008. | [OFW-4.93 lv1 a:0x2FA634] [OFW-4.93 lv1 a:0x2CC6A8] |
| The TOC slot at r2 - 5008 holds a class other than the port class. | [OFW-4.93 lv1 a:0x358CA8] |
| The send function gives the port to the event function. | [OFW-4.93 lv1 a:0x2E28D8] |
| The event function returns 0x96095A03 for a port whose byte at +148 is 0. | [OFW-4.93 lv1 a:0x2DF850-0x2DF860] |
| The send function maps 0x96095A03 to `SEND_EVENT_NO_ENTRY_R3`. | [OFW-4.93 lv1 a:0x2E28EC-0x2E28F8] |
| The event function returns 0 while the pending byte at +149 is set. | [OFW-4.93 lv1 a:0x2DF864-0x2DF86C] [OFW-4.93 lv1 a:0x2DF928] |
| The event function sets the pending byte. | [OFW-4.93 lv1 a:0x2DF870-0x2DF87C] |
| For a port with no connection at +128, the event function then returns 0. | [OFW-4.93 lv1 a:0x2DF880] |
| For a connected port, the event function takes the lock that +0 of the plug table points to. It gives the raise function the thread's lv1 context at +8 of the table and the plug at +144 of the port. | [OFW-4.93 lv1 a:0x2DF884-0x2DF8C8] |
| The event function then returns 0. | [OFW-4.93 lv1 a:0x2DF8F0] |
| The send function returns 0 for a status of 0. | [OFW-4.93 lv1 a:0x2E28DC-0x2E28E8] |

## The raise of `send_event_locally`

| Fact | Citation |
| --- | --- |
| The raise function takes the status doubleword and the bit of the plug, as `plug_status_bit` gives them. | [OFW-4.93 lv1 a:0x2C65C8-0x2C65F4] |
| The raise function returns 1 when the bit is set in the status shadow at +1696 of the context. | [OFW-4.93 lv1 a:0x2C65F8-0x2C661C] |
| When the pause flag at +1825 is set, the raise function reads the mask doubleword that +1736 names. | [OFW-4.93 lv1 a:0x2C6628] [OFW-4.93 lv1 a:0x2C6680-0x2C668C] |
| The raise function sends the interprocessor interrupt with the function at 0x2C2D24. | [OFW-4.93 lv1 a:0x2C2D24] [OFW-4.93 lv1 a:0x2C6720-0x2C672C] |
| The raise function then returns 0. | [OFW-4.93 lv1 a:0x2C6654-0x2C6658] |

## The 4.93 kernel's call of `send_event_locally`

| Fact | Citation |
| --- | --- |
| The kernel's `sc` for the call is at 0x8000000000025a34. | [OFW-4.93 lv2_kernel a:0x8000000000025a34] |
| The kernel passes the doubleword at +0x38 of a hardware thread's record in r3. | [OFW-4.93 lv2_kernel a:0x8000000000025a28-0x8000000000025a30] |

## `end_of_interrupt_ext`

| Fact | Citation |
| --- | --- |
| The 4.93 row of `END_OF_INTERRUPT_HANDLERS` holds the handler's address. | [OFW-4.93 lv1 a:0x2E9710] |
| The handler reads r3, r4 and r5, and no other register. | [OFW-4.93 lv1 a:0x2E9710] |
| The handler returns the r3 that it builds in r31. | [OFW-4.93 lv1 a:0x2E9940] |
| The vector's entry zeroes the return slots. | [OFW-4.93 lv1 a:0x0C08] |
| The handler looks up r3 in the object table. | [OFW-4.93 lv1 a:0x2E97A4-0x2E98B8] |
| The handler checks that the object's class word at +48 is the class in the TOC slot at r2 - 6984. | [OFW-4.93 lv1 a:0x2E98BC-0x2E98C8] |
| The handler checks that the object's word at +188 is 1. | [OFW-4.93 lv1 a:0x2E99A8-0x2E99B0] |
| The function at 0x2BF2FC returns the count of threads of a logical PPE, 2. | [OFW-4.93 lv1 a:0x2BF2FC] |
| The handler calls that function, and refuses an r4 that is not below the count. | [OFW-4.93 lv1 a:0x2E99B4-0x2E99C0] |
| The handler gives the PPE object, r4 and r5 to the end of interrupt function at 0x2E0B64. | [OFW-4.93 lv1 a:0x2E0B64] [OFW-4.93 lv1 a:0x2E99CC-0x2E99D8] |
| The handler maps a status of 0 from that function to r3 = 0. | [OFW-4.93 lv1 a:0x2E99DC-0x2E9A5C] |
| The handler maps 0x96095A03 and 0x96095A04 to `END_OF_INTERRUPT_WRONG_STATE_R3`. | [OFW-4.93 lv1 a:0x2E99DC-0x2E9A5C] |
| The handler maps 0x96095A05 to `END_OF_INTERRUPT_NOT_PENDING_R3`. | [OFW-4.93 lv1 a:0x2E99DC-0x2E9A5C] |
| The handler maps any other status to `LV1_INTERNAL_ERROR`, zero-extended. | [OFW-4.93 lv1 a:0x2E99DC-0x2E9A5C] |

## The end of interrupt function

| Fact | Citation |
| --- | --- |
| The end of interrupt function takes the thread's plug table at +144 + 8 x r4 of the PPE object. | [OFW-4.93 lv1 a:0x2E0B64] |
| The end of interrupt function gives the table and the plug to the function at 0x2DFEA8. | [OFW-4.93 lv1 a:0x2DFEA8] [OFW-4.93 lv1 a:0x2E0B64-0x2E0B74] |
| The function at 0x2DFEA8 returns 0x96095A04 for a plug whose slot at +16 + 8 x plug holds no port. | [OFW-4.93 lv1 a:0x2DFEA8-0x2DFEC0] |
| For a slot that holds a port, it gives the port to the port's end of interrupt at 0x2DFC5C. | [OFW-4.93 lv1 a:0x2DFC5C] [OFW-4.93 lv1 a:0x2DFEC4-0x2DFEC8] |
| The port's end of interrupt returns 0x96095A03 for a port whose byte at +148 is 0. | [OFW-4.93 lv1 a:0x2DFCB8-0x2DFCC8] |
| It then returns 0x96095A05 for a port whose pending byte at +149 is 0. | [OFW-4.93 lv1 a:0x2DFCCC-0x2DFCD4] [OFW-4.93 lv1 a:0x2DFE34-0x2DFE38] |
| It then returns 0x96095A04 for a port with no connection at +128. | [OFW-4.93 lv1 a:0x2DFCD8-0x2DFCE8] |
| It then clears the pending byte. | [OFW-4.93 lv1 a:0x2DFCF8] |
| Under the lock that +0 of the plug table points to, it then gives the clear function at 0x2C3794 the thread's lv1 context at +8 of the table and the plug at +144 of the port. | [OFW-4.93 lv1 a:0x2C3794] [OFW-4.93 lv1 a:0x2DFD00-0x2DFD3C] |
| It then releases the lock of the plug table and the port's lock at +88. | [OFW-4.93 lv1 a:0x2DFD40-0x2DFD84] |
| It then calls a method of each node of the list at +104 of the port, with the node's object at +56 and the port. The method is the slot at +16 of the vtable that +56 of the node holds. | [OFW-4.93 lv1 a:0x2DFD88-0x2DFDDC] |
| It then returns 0. | [OFW-4.93 lv1 a:0x2DFDE0] |

## The node list of a port

| Fact | Citation |
| --- | --- |
| Each port constructor empties the list at +104. | [OFW-4.93 lv1 a:0x2DF65C] [OFW-4.93 lv1 a:0x2DF708] |
| The function of `construct_event_receive_port` links no node after the constructor. | [OFW-4.93 lv1 a:0x2E2544-0x2E2650] |
| The outlet constructor of a logical SPE gives +104 of the outlet to a list insert. | [OFW-4.93 lv1 a:0x2CB274-0x2CB2A4] |
| The configure step of `configure_virtual_uart_irq` links one 88-byte node to +104 of the outlet. | [OFW-4.93 lv1 a:0x2F14C0-0x2F151C] |
| The bind step of `construct_io_irq_outlet` links one 96-byte node to +104 of the outlet. | [OFW-4.93 lv1 a:0x2C04C4-0x2C0528] |

## The virtual UART's node

| Fact | Citation |
| --- | --- |
| The configure step of `configure_virtual_uart_irq` stores the vtable, the interrupt object of the partition's virtual UART, a function descriptor and 0 at +0, +8, +16 and +24 of the node's object at +56. | [OFW-4.93 lv1 a:0x2F14EC-0x2F1500] |
| The vtable is the word in the TOC slot at r2 - 6024. | [OFW-4.93 lv1 a:0x3588B0] |
| The vtable's slot at +16 holds the function descriptor of the method at 0x2F0B78. | [OFW-4.93 lv1 a:0x362650] [OFW-4.93 lv1 a:0x3495C0] [OFW-4.93 lv1 a:0x2F0B78] |
| The descriptor at +16 of the object is the word in the TOC slot at r2 - 6016, and names the function at 0x2F118C. | [OFW-4.93 lv1 a:0x3588B8] [OFW-4.93 lv1 a:0x349800] [OFW-4.93 lv1 a:0x2F118C] |
| The method calls the function at +16 with the object at +8 and the port. | [OFW-4.93 lv1 a:0x2F0B78-0x2F0BF8] |
| That function takes the lock at +8 of the interrupt object. | [OFW-4.93 lv1 a:0x2F1194-0x2F11CC] |
| That function then gives the port to the event function when the count of set shadow bits at +2200 is above 0. | [OFW-4.93 lv1 a:0x2F11D0-0x2F11E0] |

## A device interrupt's node

| Fact | Citation |
| --- | --- |
| The bind function at 0x2C0394 takes the system's device interrupt table in r3, the interrupt id in r4 and the outlet in r5. | [OFW-4.93 lv1 a:0x2C0394] [OFW-4.93 lv1 a:0x2C03BC-0x2C03C8] |
| The bind function stores the vtable, the table, a function descriptor, 0 and the interrupt id at +0, +8, +16, +24 and +32 of the node's object at +56. | [OFW-4.93 lv1 a:0x2C04F4-0x2C050C] |
| The vtable is the word in the TOC slot at r2 - 10520. | [OFW-4.93 lv1 a:0x357720] |
| The vtable's slot at +16 holds the function descriptor of the method at 0x2BF4D8. | [OFW-4.93 lv1 a:0x361A38] [OFW-4.93 lv1 a:0x343FF8] [OFW-4.93 lv1 a:0x2BF4D8] |
| The descriptor at +16 of the object is the word in the TOC slot at r2 - 10504, and names the function at 0x2C0D44. | [OFW-4.93 lv1 a:0x357730] [OFW-4.93 lv1 a:0x344328] [OFW-4.93 lv1 a:0x2C0D44] |
| The method calls the function at +16 with the table, the port and the interrupt id. | [OFW-4.93 lv1 a:0x2BF53C-0x2BF55C] |
| Under the table's lock, that function clears the interrupt's bit in the table's pending mask at +16. | [OFW-4.93 lv1 a:0x2C0D88-0x2C0D98] |
| When the bit was set, the function clears the field 0x0007_0000 of the interrupt's word at +2072 + 4 x id, and ORs in the byte at +2328 + id shifted left by 16. It stores the word to the register at +0x8200 + 8 x id of the interrupt controller that +8 of the table points to. | [OFW-4.93 lv1 a:0x2C0DA0-0x2C0DE4] |
| The function then releases the lock and polls the controller. | [OFW-4.93 lv1 a:0x2C0E0C-0x2C0E18] |
| The poll reads the controller's pending doubleword at +0x8100, takes each bit that the mask does not hold, and sets those bits in the mask. | [OFW-4.93 lv1 a:0x2C09C8-0x2C09EC] |
| For each such bit, the poll reads the table's doubleword at +1560 + 8 x id, and goes to its event step when the doubleword is 0. | [OFW-4.93 lv1 a:0x2C0AB4-0x2C0AC0] |
| The event step gives the event function the object that the table's doubleword at +40 + 24 x id points to, when the object's word at +8, shifted right by 2, is not 0. | [OFW-4.93 lv1 a:0x2C0CBC-0x2C0CF4] |
| The bind stores the outlet in the doubleword at +40 + 24 x id. | [OFW-4.93 lv1 a:0x2C0538-0x2C057C] [OFW-4.93 lv1 a:0x2BEDD4] |
| lv1's setup gives +8 of the table the address that it looks up by the name of the Cell's I/O interface 1. | [OFW-4.93 lv1 a:0x3155A0-0x3155C8] [OFW-4.93 lv1 a:0x2BF87C] |

## The 4.93 kernel's calls of `end_of_interrupt_ext`

| Fact | Citation |
| --- | --- |
| The first call passes +0x08 and +0x10 of a thread's record, the logical PPE id and the thread, and the plug at +48 of an object. | [OFW-4.93 lv2_kernel a:0x80000000000080ec-0x8000000000008100] |
| The kernel tests r3 after the first call. | [OFW-4.93 lv2_kernel a:0x8000000000008104-0x8000000000008108] |
| The second call passes +0x08 and +0x10 of a thread's record and a plug. | [OFW-4.93 lv2_kernel a:0x8000000000008d8c-0x8000000000008d9c] |
| The second call is in the loop over the set bits of the kernel's external interrupt dispatch. The loop makes the call for a plug that holds no kernel handler, and does not read r3. | [OFW-4.93 lv2_kernel a:0x8000000000008d48-0x8000000000008da8] |

## `connect_irq_plug_ext`

| Fact | Citation |
| --- | --- |
| The 4.93 row of `IRQ_PLUG_HANDLERS` holds the address of the `connect_irq_plug_ext` handler. | [OFW-4.93 lv1 a:0x2E9DA8] |
| The handler reads r3 to r7, and no other register. | [OFW-4.93 lv1 a:0x2E9DA8] |
| The handler returns the r3 that it builds in r31. | [OFW-4.93 lv1 a:0x2E9FE8] |
| The vector's entry zeroes the return slots. | [OFW-4.93 lv1 a:0x0C08] |
| Linux makes the call for a thread of the logical PPE, with an outlet in r6. | Linux `arch/powerpc/platforms/ps3/interrupt.c`, `ps3_irq_plug_setup` |
| The handler checks the class of the object at r3 and its state word at +188, which must be 1. | [OFW-4.93 lv1 a:0x2E9F64-0x2E9F70] [OFW-4.93 lv1 a:0x2EA058-0x2EA060] |
| An r6 fails when the object table holds no object at r6, or when the object's class word at +48 is not the class that the TOC slot at r2 - 7072 holds. | [OFW-4.93 lv1 a:0x2EA18C-0x2EA198] |
| An r6 fails when the port's byte at +148 is 0. | [OFW-4.93 lv1 a:0x2EA1F8] [OFW-4.93 lv1 a:0x2EA21C-0x2EA220] |
| The handler maps the connect step's status for a byte at +148 of 0 to `IRQ_PLUG_PORT_R3`. | [OFW-4.93 lv1 a:0x2EA2A0-0x2EA2AC] |

## The plug table

| Fact | Citation |
| --- | --- |
| The logical PPE constructor gives each hardware thread a 4120-byte plug table, and keeps its address at +144 + 8 x thread of the PPE object. | [OFW-4.93 lv1 a:0x2E10E8-0x2E1134] |
| The table init starts at 0x2DF764. | [OFW-4.93 lv1 a:0x2DF764] |
| The table init stores the thread's lv1 context at +8. | [OFW-4.93 lv1 a:0x2DF7A4] |
| The table init stores 0 in the slot at +16 + 8 x plug, which holds the port connected to the plug. | [OFW-4.93 lv1 a:0x2DF7BC] |
| The table init stores 0 at +2064 + 8 x plug, an object reference, for each plug. | [OFW-4.93 lv1 a:0x2DF7C0-0x2DF7D8] |
| The table init stores 1 at +4112. | [OFW-4.93 lv1 a:0x2DF7E8] |

## The connect step

| Fact | Citation |
| --- | --- |
| The handler gives the function at 0x2E0B8C the PPE object, the thread, r5, the port object and 0. | [OFW-4.93 lv1 a:0x2E0B8C] [OFW-4.93 lv1 a:0x2EA224-0x2EA234] |
| That function gives the connect step at 0x2DF968 the port, the thread's plug table, the plug and 0. | [OFW-4.93 lv1 a:0x2DF968] [OFW-4.93 lv1 a:0x2E0B8C-0x2E0BA0] |
| The connect step fails a port whose byte at +148 is 0. | [OFW-4.93 lv1 a:0x2DFA0C-0x2DFA1C] |
| The connect step then fails a port that holds a connection at +128, and changes nothing. | [OFW-4.93 lv1 a:0x2DFA20-0x2DFA28] |
| The connect step then stores the plug table at +128 of the port, and the plug at +144. | [OFW-4.93 lv1 a:0x2DFA34] [OFW-4.93 lv1 a:0x2DFA3C] |
| The connect step then fails a table whose byte at +4112 is 0. The handler maps that status to `LV1_INTERNAL_ERROR`, zero-extended. | [OFW-4.93 lv1 a:0x2DFA2C-0x2DFA44] [OFW-4.93 lv1 a:0x2EA264-0x2EA26C] |
| The connect step then fails a plug whose slot holds a port. | [OFW-4.93 lv1 a:0x2DFA48-0x2DFA64] |
| The connect step then stores the port in the plug's slot. | [OFW-4.93 lv1 a:0x2DFA6C] |
| The connect step then stores its last argument at +2064 + 8 x plug, and releases the object that the slot held. | [OFW-4.93 lv1 a:0x2DFA70-0x2DFA90] |
| The connect step then gives the thread's lv1 context and the plug to the raise function for a port whose pending byte at +149 is set, and to the clear function for any other port. | [OFW-4.93 lv1 a:0x2DFA94-0x2DFAAC] [OFW-4.93 lv1 a:0x2DFB78-0x2DFB84] |
| The connect step then calls each entry of the list at +96 of the port. | [OFW-4.93 lv1 a:0x2DFAF8-0x2DFB4C] |
| The port constructor empties the list at +96. | [OFW-4.93 lv1 a:0x2DF658] |
| The connect step then returns 0. | [OFW-4.93 lv1 a:0x2DFB50] |
| A failure at the table check or the slot check clears +128 of the port again, and leaves the plug at +144. | [OFW-4.93 lv1 a:0x2DFC0C-0x2DFC10] |

## The plug's status bit

| Fact | Citation |
| --- | --- |
| The clear function clears the plug's bit in the status shadow at +1696 of the thread's lv1 context. It then stores the shadow doubleword in the status doubleword that +1728 of the context names. | [OFW-4.93 lv1 a:0x2C37C0-0x2C37D8] |
| The status doubleword that +1728 names is in the thread's registered bitmap, or in lv1's own doublewords when the thread registered none. | [OFW-4.93 lv1 a:0x2C3F88] [OFW-4.93 lv1 a:0x2C4134] |

## The 4.93 kernel's call of `connect_irq_plug_ext`

| Fact | Citation |
| --- | --- |
| The kernel's connect step at 0x8000000000008728 makes the call at 0x80000000000087f8. | [OFW-4.93 lv2_kernel a:0x8000000000008728] [OFW-4.93 lv2_kernel a:0x80000000000087f8] |
| The kernel passes +0x08 and +0x10 of the thread's record, the logical PPE id and the thread, in r3 and r4. | [OFW-4.93 lv2_kernel a:0x80000000000087f0-0x80000000000087f4] |
| The kernel passes in r5 the first free plug of a 256-bit map at +224 of the record, most significant bit first. | [OFW-4.93 lv2_kernel a:0x8000000000007ab4-0x8000000000007b1c] |
| The kernel makes no call when the map holds no free plug. | [OFW-4.93 lv2_kernel a:0x8000000000008790-0x80000000000087a8] |
| After the create function of the kernel's boot SPE, its caller runs a loop of four steps with the index 0 to 3. | [OFW-4.93 lv2_kernel a:0x8000000000034aa8-0x8000000000034ae8] |
| Each step passes in r6 the outlet of the class that the index names for the index 0 to 2, and the port at +88 of the SPE object for the index 3. | [OFW-4.93 lv2_kernel a:0x800000000004f6f0-0x800000000004f704] [OFW-4.93 lv2_kernel a:0x800000000004ee14-0x800000000004ee38] |
| The kernel passes 0 in r7. | [OFW-4.93 lv2_kernel a:0x800000000000879c] |

## `disconnect_irq_plug_ext`

| Fact | Citation |
| --- | --- |
| The 4.93 row of `IRQ_PLUG_HANDLERS` holds the address of the `disconnect_irq_plug_ext` handler. | [OFW-4.93 lv1 a:0x2E9A74] |
| The handler reads r3, r4 and r5 as `connect_irq_plug_ext` does, and no other register. | [OFW-4.93 lv1 a:0x2E9A74] |
| The handler first checks the logical PPE id in r3, and fails it with `IRQ_PLUG_PPE_ID_R3`. | [OFW-4.93 lv1 a:0x2E9D0C-0x2E9D14] [OFW-4.93 lv1 a:0x2E9C30-0x2E9C3C] |
| The handler then checks the thread in r4, and fails it with `IRQ_PLUG_THREAD_R3`. | [OFW-4.93 lv1 a:0x2E9D18-0x2E9D24] [OFW-4.93 lv1 a:0x2E9D6C-0x2E9D78] |
| The handler then checks the plug in r5, and fails it with `IRQ_PLUG_PLUG_R3`. | [OFW-4.93 lv1 a:0x2E9D28-0x2E9D2C] [OFW-4.93 lv1 a:0x2E9D94-0x2E9DA0] |
| The handler returns the r3 that it builds in r31, and writes no return slot. | [OFW-4.93 lv1 a:0x2E9CA4] |
| The handler returns a status of 0 from the disconnect step as `LV1_SUCCESS`. | [OFW-4.93 lv1 a:0x2E9D44-0x2E9D48] |

## The disconnect step

| Fact | Citation |
| --- | --- |
| The disconnect step takes the thread's plug table, and the port in the plug's slot. | [OFW-4.93 lv1 a:0x2E0B78-0x2E0B88] [OFW-4.93 lv1 a:0x2E07C0-0x2E07E0] |
| The disconnect step returns 0x96095A04 for a slot that holds no port. | [OFW-4.93 lv1 a:0x2E07C8-0x2E07D8] |
| The disconnect step checks the port's byte at +148 and its connection. | [OFW-4.93 lv1 a:0x2E0254-0x2E0264] [OFW-4.93 lv1 a:0x2E0268-0x2E0280] |
| The disconnect step reads the plug table at +128 of the port and the plug at +144. | [OFW-4.93 lv1 a:0x2E0268] [OFW-4.93 lv1 a:0x2E028C] |
| The disconnect step then clears the plug's bit through the clear function. | [OFW-4.93 lv1 a:0x2E02C4-0x2E02D4] |
| The disconnect step then stores 0 in the plug's slot and at +2064 + 8 x plug, and releases the object that +2064 held. | [OFW-4.93 lv1 a:0x2E02DC-0x2E02F8] |
| The disconnect step then stores 0 at +128 of the port, the connection. | [OFW-4.93 lv1 a:0x2E0300] |
| The function of the disconnect step that takes the port stores no value at +144 of the port. | [OFW-4.93 lv1 a:0x2E01FC-0x2E0430] |
| The disconnect step returns 0 while the table's byte at +4112 is set. | [OFW-4.93 lv1 a:0x2E035C-0x2E0378] |
| The disconnect step checks the table's byte at +4112. | [OFW-4.93 lv1 a:0x2E035C-0x2E037C] |
| The two port constructors clear +148 with +128. | [OFW-4.93 lv1 a:0x2DF680-0x2DF684] [OFW-4.93 lv1 a:0x2DF72C-0x2DF734] |
| The destroy function of hypercalls 19, 54 and 121 clears +148 only after it empties the port's slot and clears +128. | [OFW-4.93 lv1 a:0x2DFF94-0x2E004C] |
| The only store of 0 at +4112 runs when a scan finds each slot of the table empty. | [OFW-4.93 lv1 a:0x2E0878-0x2E08A0] |

## The 4.93 kernel's call of `disconnect_irq_plug_ext`

| Fact | Citation |
| --- | --- |
| The kernel's `sc` for the call is at 0x800000000000915C. | [OFW-4.93 lv2_kernel a:0x800000000000915C] |
| The kernel passes +0x08 and +0x10 of the thread's record at +0x38 of the kernel's object in r3 and r4. | [OFW-4.93 lv2_kernel a:0x8000000000009148] [OFW-4.93 lv2_kernel a:0x8000000000009154-0x8000000000009158] |
| The kernel passes in r5 the plug at +0x30 of the object. | [OFW-4.93 lv2_kernel a:0x800000000000914C] |
| After `LV1_SUCCESS`, the kernel clears the plug's bit in the 256-bit plug map at +224 of the thread's record. | [OFW-4.93 lv2_kernel a:0x8000000000009168-0x80000000000091AC] |

## `pause`

| Fact | Citation |
| --- | --- |
| The 4.93 row of `PAUSE_HANDLERS` holds the handler's address. | [OFW-4.93 lv1 a:0x2EB618] |
| The handler reads one input, r3, the mode. | [OFW-4.93 lv1 a:0x2EB618] |
| The handler accepts r3 only when r3 equals its own bit 63. | [OFW-4.93 lv1 a:0x2EB6B4-0x2EB6BC] |
| The vector's entry zeroes the return slots. | [OFW-4.93 lv1 a:0x0C08] |
| For a mode that passes the check, the handler stores the wake flag at +1829 of the caller's lv1 context: 1 for mode 0, and 0 for mode 1. | [OFW-4.93 lv1 a:0x2EB6DC-0x2EB700] |
| The handler then calls the pause step with that context. | [OFW-4.93 lv1 a:0x2EB704] |

## The pause step

| Fact | Citation |
| --- | --- |
| The pause step at 0x2C68C4 takes the lock of the PPE. | [OFW-4.93 lv1 a:0x2C68C4] [OFW-4.93 lv1 a:0x2C68D4-0x2C6920] |
| The step ends with no pause when the byte at +1830 and the wake flag are both nonzero. | [OFW-4.93 lv1 a:0x2C6924-0x2C692C] [OFW-4.93 lv1 a:0x2C6A5C-0x2C6A64] |
| lv1 sets the byte at +1830 when it finds the thread's decrementer negative. | [OFW-4.93 lv1 a:0x2C632C-0x2C6374] |
| lv1 clears the byte at +1830 as it returns to the thread with the decrementer at 0. | [OFW-4.93 lv1 a:0x2C425C-0x2C4280] |
| After the test of the shadow against the mask, the step sets the pause flag, the byte at +1825, to 1. | [OFW-4.93 lv1 a:0x2C6960-0x2C696C] |
| The step then runs the pause list at +1816 when the flag was 0. | [OFW-4.93 lv1 a:0x2C6970-0x2C69CC] |
| The step then releases the lock. | [OFW-4.93 lv1 a:0x2C69D0-0x2C69F0] |
| The wake check at 0x2C6AEC clears the pause flag when a status shadow doubleword, ANDed with its mask doubleword, is nonzero. | [OFW-4.93 lv1 a:0x2C6AEC] [OFW-4.93 lv1 a:0x2C6B40-0x2C6B84] |

## The 4.93 kernel's call of `pause`

| Fact | Citation |
| --- | --- |
| The kernel's idle thread calls `pause` with r3 = 0 in a loop. | [OFW-4.93 lv2_kernel a:0x800000000026517C-0x8000000000265188] |

## `configure_irq_state_bitmap`

| Fact | Citation |
| --- | --- |
| The handler looks up r3 in the partition's object table, and checks the object's class and its state word at +188. | [OFW-4.93 lv1 a:0x2EA440-0x2EA628] |
| The handler returns the r3 that it builds in r31, and writes no return slot. | [OFW-4.93 lv1 a:0x2EA598] |
| The handler translates r5 to a real address through the memory region that holds it. | [OFW-4.93 lv1 a:0x2EA79C-0x2EA7B4] |
| The function at 0x2E0BA4 takes the lv1 context of thread r4 of the PPE. | [OFW-4.93 lv1 a:0x2E0BA4] [OFW-4.93 lv1 a:0x2E0C48-0x2E0C54] |
| The function at 0x2C4120 keeps the address of the status doublewords at +1728 of the context, and the address of the mask doublewords at +1736. | [OFW-4.93 lv1 a:0x2C4120] [OFW-4.93 lv1 a:0x2C4168] [OFW-4.93 lv1 a:0x2C416C] |
| The function at 0x2C4120 adds `IRQ_MASK_OFFSET` to the bitmap's address for the mask doublewords. | [OFW-4.93 lv1 a:0x2C4120] [OFW-4.93 lv1 a:0x2C4124] |
| The function at 0x2C4120 copies the context's 32-byte status shadow at +1696 to the status doublewords. | [OFW-4.93 lv1 a:0x2C4120] [OFW-4.93 lv1 a:0x2C413C-0x2C4160] |
| For an r5 of 0, the function points the context back at lv1's own doublewords. | [OFW-4.93 lv1 a:0x2C4134] [OFW-4.93 lv1 a:0x2C4138] |
| The context constructor sets the status shadow to 0. | [OFW-4.93 lv1 a:0x2C3F78-0x2C3F84] |
| The raise function sets the bit of its plug in the status shadow. | [OFW-4.93 lv1 a:0x2C65C8] [OFW-4.93 lv1 a:0x2C6620-0x2C6634] |

## The register step

| Fact | Citation |
| --- | --- |
| The region access check and the translation can return -6 or `LV1_ACCESS_VIOLATION` (-5) with r5 marked. | [OFW-4.93 lv1 a:0x2EA8F0-0x2EA938] |
| The region access check and the translation can return `LV1_INTERNAL_ERROR`, zero-extended. | [OFW-4.93 lv1 a:0x2EA8AC] |
| The register step returns `LV1_WRONG_STATE` (-11), zero-extended, for a PPE whose byte at +192 is not 0. | [OFW-4.93 lv1 a:0x2E0BFC] [OFW-4.93 lv1 a:0x2EA940] |
| The register step returns `IRQ_STATE_BITMAP_PPE_ID_R3` for a PPE whose state word at +188 is 3 when it runs. | [OFW-4.93 lv1 a:0x2E0BF0] [OFW-4.93 lv1 a:0x2EA858] |
| The handler sets the PPE's doubleword at +128 before the register step. | [OFW-4.93 lv1 a:0x2EA820] |

## The region lookup

| Fact | Citation |
| --- | --- |
| The region lookup starts at 0x2CE74C. | [OFW-4.93 lv1 a:0x2CE74C] |
| The lookup takes the region size exponent from bits 42 to 47 of the address, and clears the address bits below the exponent, or below bit 42 for an exponent of 0. | [OFW-4.93 lv1 a:0x2CE74C-0x2CE784] |
| The lookup then finds the region at that base, and returns no region when the base plus the region size is not above the address. | [OFW-4.93 lv1 a:0x2CE798-0x2CE7A8] |

## `did_update_interrupt_mask`

| Fact | Citation |
| --- | --- |
| The 4.93 row of `INTERRUPT_MASK_HANDLERS` holds the handler's address. | [OFW-4.93 lv1 a:0x2E9354] |
| The handler returns the r3 that it builds in r29. | [OFW-4.93 lv1 a:0x2E957C] |
| The handler writes no return slot, and the vector's entry zeroes the return slots. | [OFW-4.93 lv1 a:0x0C08] |
| The handler compares the PPE object of r3 with the caller's PPE object, and r4 with the caller's thread byte at +1837 of its lv1 context. | [OFW-4.93 lv1 a:0x2E95FC-0x2E9620] |
| For the caller's own thread, the handler returns 0 and does nothing else. | [OFW-4.93 lv1 a:0x2E9624] |
| For another thread, the handler takes the lock of the PPE. | [OFW-4.93 lv1 a:0x2E9640-0x2E9670] |
| The handler then takes the lv1 context of thread r4. | [OFW-4.93 lv1 a:0x2E9678-0x2E9688] |
| The handler then gives that context to the wake check. | [OFW-4.93 lv1 a:0x2E9690] |
| The wake check does nothing when the byte at +1825 of the context is 0. | [OFW-4.93 lv1 a:0x2C6AFC-0x2C6B18] |
| A nonzero result of the wake check's test clears the byte at +1825 and runs the wake list at +1816. | [OFW-4.93 lv1 a:0x2C6B74-0x2C6B84] |
| The handler then releases the lock. | [OFW-4.93 lv1 a:0x2E9694-0x2E96A8] |
| The handler then stores priority 0 at +0x410 of the IIC of that thread. | [OFW-4.93 lv1 a:0x2E96B4-0x2E96C4] [OFW-4.93 lv1 a:0x2C2D24-0x2C2D44] |
| The register at +0x410 is the thread's interrupt generation port, and a store to it sends the thread an interprocessor interrupt. | [CBEA p:261 s:21.3.2] |
| The handler then returns 0. | [OFW-4.93 lv1 a:0x2E96C8-0x2E96D0] [OFW-4.93 lv1 a:0x2E9624] |

## The return's external interrupt raise

| Fact | Citation |
| --- | --- |
| Before the test of the shadow, the return loads the LPCR from +504 of the context. | [OFW-4.93 lv1 a:0x0FE8] [OFW-4.93 lv1 a:0x1008] |
| For a nonzero result, the return calls the raise at 0x18E0. | [OFW-4.93 lv1 a:0x18E0] [OFW-4.93 lv1 a:0x101C] |
| The raise tests `MSR[EE]` in the caller's saved MSR at +1288. | [OFW-4.93 lv1 a:0x18E0-0x18EC] |
| With `MSR[EE]` set, the raise gives SRR0 the saved pc at +1280 and SRR1 the saved MSR. | [OFW-4.93 lv1 a:0x18F0-0x18F8] |
| The raise then stores `EXTERNAL_INTERRUPT_VECTOR` as the saved pc, and `external_interrupt_msr` of the saved MSR as the saved MSR. | [OFW-4.93 lv1 a:0x18FC-0x1914] |
| With `MSR[EE]` clear, the raise sets `LPCR_MER` in the LPCR. | [OFW-4.93 lv1 a:0x191C-0x1928] |
| The return loads r11 and r12 from the saved pc and MSR, and gives the same values to HSRR0 and HSRR1. | [OFW-4.93 lv1 a:0x1038-0x103C] [OFW-4.93 lv1 a:0x1070-0x1074] |

## The mediated external interrupt take

| Fact | Citation |
| --- | --- |
| lv1's handler saves HSRR0 and HSRR1 at +16 and +24 of a frame at HSPRG0 - 28544. | [OFW-4.93 lv1 a:0x1974-0x19BC] |
| The handler reloads the LPCR from +504, which clears `LPCR_MER`. | [OFW-4.93 lv1 a:0x1A40] [OFW-4.93 lv1 a:0x1A5C] |
| The handler has a second copy of the test of the shadow against the mask. | [OFW-4.93 lv1 a:0x1A84-0x1AD4] |
| For a nonzero result, the function at 0x1870 enters the vector at +496 with the MSR of `external_interrupt_msr`, and gives the guest's SRR0 and SRR1 the saved HSRR0 and HSRR1. | [OFW-4.93 lv1 a:0x1870] [OFW-4.93 lv1 a:0x188C-0x18C0] |
| The handler's `hrfid` loads these registers. | [OFW-4.93 lv1 a:0x1AF0-0x1B84] |
| For a zero result, the handler skips the function at 0x1870. | [OFW-4.93 lv1 a:0x1AD4] |
| For a zero result, the handler's `hrfid` returns to the interrupted address, and SRR0 and SRR1 keep their values from before the interrupt. | [OFW-4.93 lv1 a:0x1AF8-0x1B10] [OFW-4.93 lv1 a:0x1B2C-0x1B40] |
| When the function at 0x1870 enters no vector, it sets `LPCR_MER` again. | [OFW-4.93 lv1 a:0x18D0-0x18DC] |
| The function enters no vector for a saved `MSR[EE]` of 0. | [OFW-4.93 lv1 a:0x187C] |
| The function enters no vector when the bytes at +1832 and +1833 of the context are both set. | [OFW-4.93 lv1 a:0x1880-0x1888] [OFW-4.93 lv1 a:0x18C4-0x18CC] |

## The interprocessor interrupt take

| Fact | Citation |
| --- | --- |
| The raise function gives the function at 0x2C2D24 the IIC object at +1584 of the thread's context, and priority 0. | [OFW-4.93 lv1 a:0x2C2D24] [OFW-4.93 lv1 a:0x2C6720-0x2C672C] |
| The function at 0x2C2D24 stores the priority at +0x410 of the IIC registers of that thread. | [OFW-4.93 lv1 a:0x2C2D24-0x2C2D44] |
| The register at +0x410 is the thread's interrupt generation port. | [CBE-Handbook p:268 s:9.6.2.4] |
| The IIC signals the interrupt to the thread while its priority is below the thread's current priority level. | [CBE-Handbook p:265 s:9.6.2.2] |
| lv1 sets that level to 0xF8 after each drain of the pending port. | [OFW-4.93 lv1 a:0x2C2EC8-0x2C2F08] |
| The context constructor stores the LPCR at +504. | [OFW-4.93 lv1 a:0x2C3DCC] |
| The constructor's caller gives it the real mode limit selector of the function at 0x2B9E00, with bits 61 and 62 set. | [OFW-4.93 lv1 a:0x2B9E00-0x2B9E98] [OFW-4.93 lv1 a:0x2C56CC-0x2C56D4] [OFW-4.93 lv1 a:0x2C5714] |
| An LPCR with bits 61 and 62 set has LPCR\[LPES\] = 0b01, and LPES bit 0 = 0. | [CBE-Handbook p:306 s:10.4.3] |
| With LPES bit 0 = 0, a thread out of hypervisor state can take a direct external interrupt whatever its `MSR[EE]`. | [CBE-Handbook p:276 s:9.7] |
| lv1's external interrupt vector is at 0x500. | [OFW-4.93 lv1 a:0x0500-0x0524] |
| The handler at 0x1930 stores its own address at HSPRG0 - 27120 before its `hrfid`. | [OFW-4.93 lv1 a:0x1AEC-0x1AF4] |
| The handler saves the thread's registers, HSRR0 and HSRR1 in the frame at HSPRG0 - 28544. | [OFW-4.93 lv1 a:0x1930-0x19D8] |
| The handler's body at 0x2C62D0 drains the thread's interrupt pending port at +0x408. | [OFW-4.93 lv1 a:0x2C62D0] [OFW-4.93 lv1 a:0x2C6320-0x2C6328] [OFW-4.93 lv1 a:0x2C2E84-0x2C2EBC] |
| The drain consumes an entry whose type bit 33 is set, and does nothing else for it. | [CBE-Handbook p:266 s:9.6.2.3] |
| A negative decrementer sets the byte at +1830 and the decrementer to 0x7FFFFFFF. | [OFW-4.93 lv1 a:0x2C636C-0x2C637C] |
| The handler then sets the decrementer to 0 when the byte at +1833 is 0. | [OFW-4.93 lv1 a:0x1A44] [OFW-4.93 lv1 a:0x1B88-0x1BA0] |
| For a thread in hypervisor state with `MSR[PR]` = 0 and the byte at +1832 clear, the handler returns with no shadow test. | [OFW-4.93 lv1 a:0x1A38-0x1A60] |
| Before the shadow test, the handler can switch the hardware thread to another lv1 context. | [OFW-4.93 lv1 a:0x1A08-0x1A34] [OFW-4.93 lv1 a:0x1A6C-0x1A80] |
| No image read gives the three functions that the handler calls on each entry. | [OFW-4.93 lv1 a:0x1A00-0x1A04] [OFW-4.93 lv1 a:0x2C631C] [OFW-4.93 lv1 a:0x1ADC] |
| The `sc` vector's return calls the third of these functions too. | [OFW-4.93 lv1 a:0x1024] |

## The context bytes

| Fact | Citation |
| --- | --- |
| The handler reads the bytes at +1826, +1832 and +1833 of the thread's lv1 context, at HSPRG0 - 28544. | [OFW-4.93 lv1 a:0x1AD0] |
| The context constructor clears the three bytes. | [OFW-4.93 lv1 a:0x2C3EB4] [OFW-4.93 lv1 a:0x2C3FB8] [OFW-4.93 lv1 a:0x2C3FD0-0x2C3FD4] |
| The opening function of the bracket starts at 0x304F50. | [OFW-4.93 lv1 a:0x304F50] |
| The opening function saves the MSR in the caller's record. | [OFW-4.93 lv1 a:0x304F6C-0x304F74] |
| For a saved `MSR[EE]` of 0 and a clear +1833, the opening function then sets +1833 and marks the record. | [OFW-4.93 lv1 a:0x305024-0x305044] [OFW-4.93 lv1 a:0x2C3590-0x2C3594] |
| The opening function then clears +1832. | [OFW-4.93 lv1 a:0x304FA8-0x304FAC] [OFW-4.93 lv1 a:0x2C3584-0x2C3588] |
| The opening function then sets `MSR[EE]`. | [OFW-4.93 lv1 a:0x304FEC-0x304FF4] |
| The closing function starts at 0x304E48. | [OFW-4.93 lv1 a:0x304E48] |
| The closing function clears `MSR[EE]`. | [OFW-4.93 lv1 a:0x304E60-0x304E64] |
| The closing function then sets +1832. | [OFW-4.93 lv1 a:0x304ECC-0x304ED0] [OFW-4.93 lv1 a:0x2C4920-0x2C4934] |
| For a marked record, the closing function then clears +1833. | [OFW-4.93 lv1 a:0x304ED4-0x304EDC] [OFW-4.93 lv1 a:0x304F14-0x304F18] [OFW-4.93 lv1 a:0x2C4838-0x2C4840] |
| The closing function then restores `MSR[EE]` from the record. | [OFW-4.93 lv1 a:0x304EE0-0x304EE4] [OFW-4.93 lv1 a:0x304F1C-0x304F20] |
| The caller at 0x2E5A90 keeps the record in its own stack frame, and closes the bracket before it returns. | [OFW-4.93 lv1 a:0x2E5A90] [OFW-4.93 lv1 a:0x2E5A9C-0x2E5AE0] |
| One other function sets +1832. | [OFW-4.93 lv1 a:0x375238-0x375240] |
| With +1833 clear and `MSR[EE]` set, the function at 0x1870 enters the vector whatever +1832 holds. | [OFW-4.93 lv1 a:0x1870] [OFW-4.93 lv1 a:0x1880-0x18CC] |
| The entry test acts on +1832 only for a thread in hypervisor state. | [OFW-4.93 lv1 a:0x1A38-0x1A60] |
| On the path of a negative decrementer, with +1833 clear, the handler clears +1830 and sets the decrementer to 0. | [OFW-4.93 lv1 a:0x1B88-0x1BA0] |
| With +1832 set, the handler then gives the interrupted context the saved pc `MEDIATED_UNDELIVERED_PC`, and clears bits 48 to 63 of its MSR. | [OFW-4.93 lv1 a:0x1BA4-0x1BBC] [OFW-4.93 lv1 a:0x1840-0x1868] |
| Three lv1 functions set +1826, then signal the thread unless +1825 is set. | [OFW-4.93 lv1 a:0x2C5A60-0x2C5A80] [OFW-4.93 lv1 a:0x2C6750-0x2C6784] [OFW-4.93 lv1 a:0x2C7104-0x2C7124] |
| One of the three is the loop that each hardware thread runs from lv1's start. | [OFW-4.93 lv1 a:0x3AF148-0x3AF14C] |
| With +1826 set, the handler saves the context for a switch. | [OFW-4.93 lv1 a:0x1A6C-0x1A7C] [OFW-4.93 lv1 a:0x1CFC-0x1D90] |

## The external interrupt vector

| Fact | Citation |
| --- | --- |
| Each logical PPE gets new lv1 contexts. | [OFW-4.93 lv1 a:0x2E1048] [OFW-4.93 lv1 a:0x2C5758] |
| The context constructor stores `EXTERNAL_INTERRUPT_VECTOR` at +496 of each context. | [OFW-4.93 lv1 a:0x2C3DB8] [OFW-4.93 lv1 a:0x2C3DC8] |
| One other function stores at +496 of a context. | [OFW-4.93 lv1 a:0x2E82EC] |
| That function stores 0x28B4, a trampoline slot of lv1. | [OFW-4.93 lv1 a:0x2E8584-0x2E85A8] [OFW-4.93 lv1 a:0x3584E8] |
| The store's function has one caller, in a wrapper. | [OFW-4.93 lv1 a:0x2E8858] [OFW-4.93 lv1 a:0x2E8848] |
| The wrapper has one caller, in the start function. | [OFW-4.93 lv1 a:0x3B01EC] [OFW-4.93 lv1 a:0x3B0114] |
| No word of the image holds the OPD entry of the store's function or of the wrapper. | [OFW-4.93 lv1 a:0x348BB8] [OFW-4.93 lv1 a:0x348BD0] |
| lv1's start list holds the OPD entry of the start function with the thread limit 1. | [OFW-4.93 lv1 a:0x3C22F0-0x3C22FC] [OFW-4.93 lv1 a:0x34C2A8] |
| Each hardware thread walks the start list once at lv1's start. | [OFW-4.93 lv1 a:0x3AF148] [OFW-4.93 lv1 a:0x2C70A0] |
| The walk calls an entry only on a thread whose PIR is below its limit. | [OFW-4.93 lv1 a:0x3AE8C0-0x3AE8E0] |
| The start function makes the partition with the fixed id 1. | [OFW-4.93 lv1 a:0x3B0158-0x3B0160] [OFW-4.93 lv1 a:0x2CCFD8] |
| `get_logical_partition_id` returns that id for that partition. | [OFW-4.93 lv1 a:0x2EBDC0] |
| The start function gives that partition alone to the wrapper. | [OFW-4.93 lv1 a:0x3B01E8-0x3B01EC] |
| The store's function stores 0x28B4 only in the contexts of the logical PPE that it makes for that partition. | [OFW-4.93 lv1 a:0x2E854C] [OFW-4.93 lv1 a:0x2E8564] |

## The 4.93 kernel's calls of `did_update_interrupt_mask`

| Fact | Citation |
| --- | --- |
| The kernel makes the call at three sites. Each site passes +0x08 and +0x10 of a thread's record, the logical PPE id and the thread. | [OFW-4.93 lv2_kernel a:0x8000000000007fe0-0x8000000000007fec] [OFW-4.93 lv2_kernel a:0x8000000000008070-0x800000000000807c] [OFW-4.93 lv2_kernel a:0x8000000000008e48-0x8000000000008e54] |
| The first two sites are in the kernel's mask update. | [OFW-4.93 lv2_kernel a:0x8000000000007e94] |
| The mask update compares its record with SPRG0. It continues when SPRG0 holds the record's address, or when the halfword at +0xC0 of the record is 3. | [OFW-4.93 lv2_kernel a:0x8000000000007ed0-0x8000000000007ee4] |
| The mask update then makes the call only for a halfword of 1 to 3, and only when a mask doubleword gains a bit. | [OFW-4.93 lv2_kernel a:0x8000000000007f18-0x800000000000806c] |

## The construct handler's steps

| Fact | Citation |
| --- | --- |
| The 4.93 row of `IO_IRQ_OUTLET_HANDLERS` holds the address of the `construct_io_irq_outlet` handler. | [OFW-4.93 lv1 a:0x2C0604] |
| The handler reads one input, r3, the interrupt id. | [OFW-4.93 lv1 a:0x2C0618] |
| The handler returns the r3 that it builds in r31. | [OFW-4.93 lv1 a:0x2C08C4] |
| The handler first refuses an interrupt id above `IO_IRQ_INTERRUPT_ID_MAX`. | [OFW-4.93 lv1 a:0x2C06B0-0x2C06C0] |
| The handler then allocates a 152-byte object. | [OFW-4.93 lv1 a:0x2C06C8-0x2C06E4] |
| The handler then constructs the object as an outlet of the calling partition. | [OFW-4.93 lv1 a:0x2C06F4] |
| After the bind, the handler puts the outlet in the slot of the partition's object table that the outlet's id names. | [OFW-4.93 lv1 a:0x2C077C-0x2C083C] |
| The handler then stores the outlet's id, the doubleword at +72, in the return slot of r4, HSPRG0 - 0x6A38, and returns 0. | [OFW-4.93 lv1 a:0x2C084C-0x2C085C] |
| The handler writes no other return slot, and the vector's entry zeroes the return slots. | [OFW-4.93 lv1 a:0x0C08] |
| The handler returns `LV1_RESOURCE_SHORTAGE`, zero-extended, from one exit. | [OFW-4.93 lv1 a:0x2C0914-0x2C091C] |
| A failed allocation goes to that exit. | [OFW-4.93 lv1 a:0x2C06E4] |
| A nonzero status of the constructor goes to that exit. | [OFW-4.93 lv1 a:0x2C06F8-0x2C0700] |

## The outlet constructor

| Fact | Citation |
| --- | --- |
| The outlet constructor at 0x2DF6B8 calls the object constructor at 0x2CC64C. | [OFW-4.93 lv1 a:0x2DF6B8] [OFW-4.93 lv1 a:0x2CC64C] [OFW-4.93 lv1 a:0x2DF6F0] |
| The outlet constructor leaves +128 at 0, for no connection. | [OFW-4.93 lv1 a:0x2DF734] |
| The kernel's boot address space takes its id from the same object table. | [OFW-4.93 lv1 a:0x2CC6EC] |

## The bind function

| Fact | Citation |
| --- | --- |
| The bind function starts at 0x2C0394. | [OFW-4.93 lv1 a:0x2C0394] |
| The bind function returns a nonzero status when it fails. | [OFW-4.93 lv1 a:0x2C05F4-0x2C05FC] |
| The bind fails when the io irq table's doubleword at +1560 + 8 x id is not 0. | [OFW-4.93 lv1 a:0x2C0428-0x2C0438] |

## The 4.93 kernel's call of `construct_io_irq_outlet`

| Fact | Citation |
| --- | --- |
| The kernel's port setup sends hypercall 120 for an interrupt object of type 1. | [OFW-4.93 lv2_kernel a:0x8000000000096428-0x800000000009642C] |
| The port setup passes in r3 the doubleword at +24 of the object. | [OFW-4.93 lv2_kernel a:0x8000000000096430-0x8000000000096438] |
| For r3 = 0, the port setup keeps r4 as the outlet. | [OFW-4.93 lv2_kernel a:0x8000000000096444] [OFW-4.93 lv2_kernel a:0x8000000000096488] |
| The initializer of an interrupt object stores the type at +16 and the interrupt id at +24. | [OFW-4.93 lv2_kernel a:0x8000000000096340-0x8000000000096344] |
| One kernel function gives the initializer the type 1 and its own r6 as the interrupt id. | [OFW-4.93 lv2_kernel a:0x800000000009468C-0x8000000000094690] |

## The destruct handler's checks

| Fact | Citation |
| --- | --- |
| The 4.93 row of `IO_IRQ_OUTLET_HANDLERS` holds the address of the `destruct_io_irq_outlet` handler. | [OFW-4.93 lv1 a:0x2BFC70] |
| The handler reads one input, r3, the outlet id. | [OFW-4.93 lv1 a:0x2BFC84] |
| The handler returns the r3 that it builds in r31, and writes no return slot. | [OFW-4.93 lv1 a:0x2BFE90] |
| The handler first checks that r3 is inside the range of the partition's object table. | [OFW-4.93 lv1 a:0x2BFCF4-0x2BFD48] |
| The handler then checks that the function at 0x2C9DB4 returns 0 for r3. | [OFW-4.93 lv1 a:0x2C9DB4] [OFW-4.93 lv1 a:0x2BFD4C-0x2BFD60] |
| The handler then checks that the table holds an object at r3. | [OFW-4.93 lv1 a:0x2BFDC0-0x2BFE08] |
| The handler then checks that the object's class word at +48 is the class in the TOC slot at r2 - 10544. | [OFW-4.93 lv1 a:0x2BFE0C-0x2BFE18] |
| The TOC slot at r2 - 10544 holds the class of a port and of an outlet. | [OFW-4.93 lv1 a:0x357708] [OFW-4.93 lv1 a:0x3580D8] |
| The handler then checks that the byte at +148 is not 0. It reads the byte under the lock at +88. | [OFW-4.93 lv1 a:0x2BFEEC-0x2BFF50] |
| Hypercall 120 gives the outlet constructor the word of the TOC slot at r2 - 10536. | [OFW-4.93 lv1 a:0x2C06D0] [OFW-4.93 lv1 a:0x2C06F0] |
| The outlet constructor stores that word at +136. | [OFW-4.93 lv1 a:0x2DF710] |

## The objects that fail the destruct checks

| Fact | Citation |
| --- | --- |
| The word of the TOC slot at r2 - 7896 is not the word of the TOC slot at r2 - 10536. | [OFW-4.93 lv1 a:0x358160] [OFW-4.93 lv1 a:0x357710] |
| `select_virtual_address_space` compares the class of an address space with the class in the TOC slot at r2 - 6976. | [OFW-4.93 lv1 a:0x2EB188-0x2EB18C] |
| The TOC slot at r2 - 6976 holds a class other than the class of a port and of an outlet. | [OFW-4.93 lv1 a:0x3584F8] |
| The configure step of `configure_virtual_uart_irq` gives the outlet constructor the word of the TOC slot at r2 - 6032. | [OFW-4.93 lv1 a:0x2F14AC] |
| The outlet constructor has two callers other than hypercall 120. | [OFW-4.93 lv1 a:0x219D00] [OFW-4.93 lv1 a:0x2F14AC] |
| The caller at 0x219D00 gives the word of the TOC slot at r2 - 31024, which is not the word of the TOC slot at r2 - 10536. | [OFW-4.93 lv1 a:0x35270C] [OFW-4.93 lv1 a:0x357714] |

## The destroy function of an outlet

| Fact | Citation |
| --- | --- |
| After its checks, the handler calls the destroy function at 0x2DFECC. | [OFW-4.93 lv1 a:0x2DFECC] [OFW-4.93 lv1 a:0x2BFF64] |
| The handler then returns 0. | [OFW-4.93 lv1 a:0x2BFF68-0x2BFF70] |
| The handler gives r3 0xFFFF8000 for a status other than 0 and 0x96095A03. | [OFW-4.93 lv1 a:0x2BFF84-0x2BFF8C] |
| The destroy function returns only 0 or 0x96095A03. | [OFW-4.93 lv1 a:0x2DFF2C-0x2DFF34] [OFW-4.93 lv1 a:0x2E00E8] [OFW-4.93 lv1 a:0x2E00F4] [OFW-4.93 lv1 a:0x2E0120] |
| Under the outlet's lock, the destroy function returns 0x96095A03 for an outlet whose byte at +148 is 0. | [OFW-4.93 lv1 a:0x2DFF28-0x2DFF38] |
| The handler maps the status 0x96095A03 to `IO_IRQ_OUTLET_DESTRUCT_NO_ENTRY_R3`. | [OFW-4.93 lv1 a:0x2BFF74-0x2BFF80] |
| The destroy function then calls a method of each entry of the list at +112. | [OFW-4.93 lv1 a:0x2DFF3C-0x2DFF90] |
| Hypercall 120 puts one entry on that list, with the interrupt id at +64. | [OFW-4.93 lv1 a:0x2C0704-0x2C0754] |
| The entry's method gives the interrupt id to the unbind function at 0x2BFFAC. | [OFW-4.93 lv1 a:0x2C0370-0x2C0390] [OFW-4.93 lv1 a:0x2BFFAC] |
| For an outlet with a connection at +128, the destroy function then clears the plug's bit through the clear function. | [OFW-4.93 lv1 a:0x2C3794] [OFW-4.93 lv1 a:0x2DFFDC-0x2DFFF0] |
| The destroy function then stores 0 in the plug's slot and at +2064 + 8 x plug of the plug table, and releases the object that +2064 held. | [OFW-4.93 lv1 a:0x2DFFF8-0x2E0014] |
| The destroy function then stores 0 at +128. | [OFW-4.93 lv1 a:0x2E001C] |
| The destroy function then clears +148. | [OFW-4.93 lv1 a:0x2E004C] |
| The destroy function clears the slot of the partition's object table that the outlet's id names. | [OFW-4.93 lv1 a:0x2E003C-0x2E00DC] |
| The destroy function then gives up its references to the outlet through the release function at 0x2BEE78. | [OFW-4.93 lv1 a:0x2BEE78] [OFW-4.93 lv1 a:0x2E00F0] |
| The release function puts an object with no reference on a list for a later free. | [OFW-4.93 lv1 a:0x2BEEA0-0x2BEED0] |

## The unbind function

| Fact | Citation |
| --- | --- |
| The unbind function clears the interrupt's bit at +16 of the io irq table. | [OFW-4.93 lv1 a:0x2C005C-0x2C0070] |
| The unbind function clears the mask 0x00070000 in the word at +2072 + 4 x id of the table, and stores that word also at +0x8200 + 8 x id of the region that +8 of the table names. | [OFW-4.93 lv1 a:0x2C003C-0x2C0080] |
| The unbind function then clears the table's entry at +40 + 24 x id through the function at 0x2BEF4C. | [OFW-4.93 lv1 a:0x2C0184-0x2C01A8] [OFW-4.93 lv1 a:0x2BEF4C] [OFW-4.93 lv1 a:0x2BEF90] |

## The window of the io irq table

| Fact | Citation |
| --- | --- |
| The io irq table's constructor stores its third argument at +8. | [OFW-4.93 lv1 a:0x2BF87C] |
| The function that allocates the table gives the constructor the value that the lookup at 0x2BB3AC returns. | [OFW-4.93 lv1 a:0x2BB3AC] [OFW-4.93 lv1 a:0x3155A0-0x3155C8] |
| The lookup finds that value by the name `be.0.ioif1.addr`. | [OFW-4.93 lv1 a:0x2BB3B0] [OFW-4.93 lv1 a:0x357418-0x35741C] [OFW-4.93 lv1 a:0x326128-0x326134] |

## The 4.93 kernel's call of `destruct_io_irq_outlet`

| Fact | Citation |
| --- | --- |
| The kernel's port teardown sends hypercall 121 for an interrupt object of type 1. | [OFW-4.93 lv2_kernel a:0x8000000000096378-0x8000000000096390] |
| The teardown passes in r3 the doubleword that its r4 points to. | [OFW-4.93 lv2_kernel a:0x8000000000096394-0x800000000009639C] |
| For an object of type 2, the teardown sends hypercalls 198 and 19. | [OFW-4.93 lv2_kernel a:0x80000000000963B4-0x80000000000963D4] |
