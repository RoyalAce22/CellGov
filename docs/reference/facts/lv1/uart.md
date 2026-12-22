# The virtual UART hypercalls and services

The facts of the virtual UART hypercalls `read_virtual_uart`,
`write_virtual_uart`, `set_virtual_uart_param`, `get_virtual_uart_param`
and `configure_virtual_uart_irq`, and of the two lv1 services that hold
the peers of the GameOS kernel's service ports: the dispatcher manager
and the system manager. The facts come from the 4.93 `lv1.self` and the
4.93 LV2 kernel, decrypted offline and read with `cellgov dev disasm`,
and from captures of the reference console. The repository holds no
byte of either image. The ABI facts are in `cellgov_ps3_abi::lv1::uart`,
and the handlers are in the virtual UART group of `cellgov_lv1`.

## `configure_virtual_uart_irq`

| Fact | Citation |
| --- | --- |
| The 4.93 row of `VIRTUAL_UART_IRQ_HANDLERS` holds the handler's address. | [OFW-4.93 lv1 a:0x2F2810] |
| The handler reads r3 and no other register. | [OFW-4.93 lv1 a:0x2F2824] |
| The handler returns the r3 that it builds in r31. | [OFW-4.93 lv1 a:0x2F2A48] |
| The vector's entry zeroes the return slots. | [OFW-4.93 lv1 a:0x0C08] |
| The handler checks the address range, the region, the class, the size, the page and the page array, in this order. The first failure is the answer. | [OFW-4.93 lv1 a:0x2F289C-0x2F28A8] [OFW-4.93 lv1 a:0x2F28BC-0x2F28F8] [OFW-4.93 lv1 a:0x2F28FC-0x2F2910] [OFW-4.93 lv1 a:0x2F2914-0x2F2924] [OFW-4.93 lv1 a:0x2F2928-0x2F2944] [OFW-4.93 lv1 a:0x2F2948-0x2F2950] |
| The handler refuses an r3 above `VIRTUAL_UART_IRQ_ADDRESS_MAX`, unsigned. | [OFW-4.93 lv1 a:0x2F289C-0x2F28A8] |
| The handler looks up the memory region that holds r3 with the function at 0x2CE74C, as `configure_irq_state_bitmap` does. | [OFW-4.93 lv1 a:0x2CE74C] [OFW-4.93 lv1 a:0x2F28BC-0x2F28F8] |
| The handler checks the region's class at +72 against the class in the TOC slot at r2 - 5872. | [OFW-4.93 lv1 a:0x2F28FC-0x2F2910] |
| The TOC slot at r2 - 5872 and the slot at r2 - 7048 that `configure_irq_state_bitmap` checks hold the same class. | [OFW-4.93 lv1 a:0x358948] [OFW-4.93 lv1 a:0x3584B0] |
| The handler refuses a region with fewer than `VIRTUAL_UART_IRQ_BITMAP_BYTES` bytes from r3 to its end. | [OFW-4.93 lv1 a:0x2F2914-0x2F2924] |
| The handler takes the region's page size from the exponent at +160. | [OFW-4.93 lv1 a:0x2F290C] |
| The handler refuses a bitmap whose first byte and the byte after its end are in two pages. | [OFW-4.93 lv1 a:0x2F2928-0x2F2944] |
| The page test uses the offset of r3 from the region's base. | [OFW-4.93 lv1 a:0x2F2914] |
| Each PPE page size is a multiple of 4 KB. | [CBE-Handbook p:88 s:4.2.6.6] |
| The handler refuses a region with no page array at +176. | [OFW-4.93 lv1 a:0x2F2948-0x2F2950] |

## The configure step

| Fact | Citation |
| --- | --- |
| The handler translates r3 to a real address through the region's page array. | [OFW-4.93 lv1 a:0x2F2954-0x2F2984] |
| The handler gives the function at 0x2F13FC the partition's virtual UART interrupt object, at +0x120 of the partition, and the real address. | [OFW-4.93 lv1 a:0x2F13FC] [OFW-4.93 lv1 a:0x2F2958-0x2F298C] |
| The function returns 5 when the object holds an outlet at +16. | [OFW-4.93 lv1 a:0x2F1474-0x2F1480] |
| The handler maps 5 to `CONFIGURE_VIRTUAL_UART_IRQ_CONFIGURED_R3`. | [OFW-4.93 lv1 a:0x2F2990-0x2F2994] [OFW-4.93 lv1 a:0x2F2A90-0x2F2A98] |
| The function then allocates a 152-byte object and constructs it with the function at 0x2DF6B8. | [OFW-4.93 lv1 a:0x2DF6B8] [OFW-4.93 lv1 a:0x2F1484-0x2F14B0] |
| The function at 0x2DF6B8 has the instructions and the TOC slots of the event receive port constructor. | [OFW-4.93 lv1 a:0x2DF60C-0x2DF6B4] [OFW-4.93 lv1 a:0x2DF6B8-0x2DF760] |
| A failed allocation returns `LV1_RESOURCE_SHORTAGE`, zero-extended. | [OFW-4.93 lv1 a:0x2F1494-0x2F14A0] [OFW-4.93 lv1 a:0x2F2AA0-0x2F2AB4] |
| The function then links one 88-byte node to +104 of the outlet. | [OFW-4.93 lv1 a:0x2F14C0-0x2F151C] |
| The function then checks that the region is live and is the caller's. | [OFW-4.93 lv1 a:0x2F1528-0x2F1568] [OFW-4.93 lv1 a:0x2F1790-0x2F17DC] |
| A region that fails the live check gives `CONFIGURE_VIRTUAL_UART_IRQ_NO_REGION_R3`. | [OFW-4.93 lv1 a:0x2F17C8-0x2F17D8] [OFW-4.93 lv1 a:0x2F29BC-0x2F29D4] |
| The function then keeps the real address at +48, the region at +24 and the outlet at +16 of the object. | [OFW-4.93 lv1 a:0x2F15C4-0x2F15CC] [OFW-4.93 lv1 a:0x2F15E8-0x2F15EC] |
| The function then copies the object's 32-byte shadow at +56 to the bitmap. | [OFW-4.93 lv1 a:0x2F15FC-0x2F1620] |
| The function then puts the outlet in the slot of the object table that the outlet's id at +72 names. | [OFW-4.93 lv1 a:0x2F1624-0x2F16F0] |
| The function then gives the outlet to the event function at 0x2DF808 when the count of set shadow bits at +2200 is above 0. | [OFW-4.93 lv1 a:0x2DF808] [OFW-4.93 lv1 a:0x2F16F4-0x2F1708] |
| The handler then stores the outlet's id in the return slot of r4, and returns 0. | [OFW-4.93 lv1 a:0x2F2A6C-0x2F2A8C] |

## The irq outlet

| Fact | Citation |
| --- | --- |
| The constructor stores the word in the TOC slot at r2 - 6032 at +136 of the outlet. | [OFW-4.93 lv1 a:0x2F14AC] [OFW-4.93 lv1 a:0x2DF710] |
| That word is not the word that a port holds at +136. | [OFW-4.93 lv1 a:0x3588A8] [OFW-4.93 lv1 a:0x358160] |

## The shadow

| Fact | Citation |
| --- | --- |
| The init function of the virtual UART interrupt object starts at 0x2F1258. | [OFW-4.93 lv1 a:0x2F1258] |
| The init function stores 0 at +16, the outlet. | [OFW-4.93 lv1 a:0x2F12AC] |
| The init function stores at +48 the address of the object's own doublewords at +88. | [OFW-4.93 lv1 a:0x2F1270] [OFW-4.93 lv1 a:0x2F12BC] |
| The init function stores 0 in +56 to +87, the shadow. | [OFW-4.93 lv1 a:0x2F130C-0x2F1318] |
| The init function stores 0 at +2200, the count of set shadow bits. | [OFW-4.93 lv1 a:0x2F1308] |
| The raise step sets a shadow bit, adds 1 to the count, and stores the shadow doubleword at the address that +48 holds. | [OFW-4.93 lv1 a:0x2F225C-0x2F2278] |
| The raise step runs only when the endpoint's interrupt mask at +152 holds a bit of the event. | [OFW-4.93 lv1 a:0x2F221C-0x2F2238] |
| The endpoint constructor sets the mask to 0. | [OFW-4.93 lv1 a:0x2F18DC] |
| The mask setter is a step of the worker of `set_virtual_uart_param`. | [OFW-4.93 lv1 a:0x2F3F40-0x2F3F8C] [OFW-4.93 lv1 a:0x2F3C0C] |
| The handler of `set_virtual_uart_param` calls that worker. | [OFW-4.93 lv1 a:0x2F419C] |

## The 4.93 kernel's call of `configure_virtual_uart_irq`

| Fact | Citation |
| --- | --- |
| The kernel makes the call in the function at 0x8000000000017ad0. | [OFW-4.93 lv2_kernel a:0x8000000000017ad0] |
| The kernel calls that function again until it returns 0. | [OFW-4.93 lv2_kernel a:0x8000000000017cac-0x8000000000017cb8] |
| The kernel stores the outlet id after r3 = 0. | [OFW-4.93 lv2_kernel a:0x8000000000017b10-0x8000000000017b20] |
| On the console, the kernel's stored outlet id is the `outlet` of `GAME_OS_VIRTUAL_UART_IRQ_CALLS`. | `VIRTUAL_UART_IRQ_OUTLET_CAPTURE` |

## `get_virtual_uart_param`

| Fact | Citation |
| --- | --- |
| The 4.93 row of `VIRTUAL_UART_PARAM_HANDLERS` holds the handler's address. | [OFW-4.93 lv1 a:0x2F3A68] |
| The handler keeps r3 and r4. | [OFW-4.93 lv1 a:0x2F3A78] [OFW-4.93 lv1 a:0x2F3A90] |
| The handler zeroes a stack slot, and gives r3, r4 and the slot to the worker. | [OFW-4.93 lv1 a:0x2F3AF0-0x2F3B04] |
| The handler then stores the slot in the return slot of r4. | [OFW-4.93 lv1 a:0x2F3B08-0x2F3B18] |
| The handler returns the worker's r3. | [OFW-4.93 lv1 a:0x2F3B7C] |
| The vector's entry zeroes the return slots. | [OFW-4.93 lv1 a:0x0C08] |
| The worker starts at 0x2F34E0. It first refuses an r3 above `VIRTUAL_UART_PORT_MAX`. | [OFW-4.93 lv1 a:0x2F34E0] [OFW-4.93 lv1 a:0x2F34F8] |
| The worker then reads the port's endpoint from the slot of r3 in the table at +152 of the virtual UART object, at +0x120 of the partition. | [OFW-4.93 lv1 a:0x2F34FC-0x2F3580] |
| The worker refuses a slot with no endpoint. | [OFW-4.93 lv1 a:0x2F3584-0x2F35C0] |
| The worker then refuses an r4 above `VIRTUAL_UART_PARAM_MAX`. | [OFW-4.93 lv1 a:0x2F35C4-0x2F35D8] |
| The worker then reads the parameter through a table of eight entries, stores it in the slot, and returns 0. | [OFW-4.93 lv1 a:0x2F35F0-0x2F3628] |
| The worker's entry for 7 locks the endpoint at +80, gives the endpoint to the function at 0x2F0CC4, and stores that function's r3 as the value. | [OFW-4.93 lv1 a:0x2F0CC4] [OFW-4.93 lv1 a:0x2F3900-0x2F3954] [OFW-4.93 lv1 a:0x2F367C-0x2F36A0] |
| The function at 0x2F0CC4 computes the bits of `virtual_uart_status` from the endpoint and its peer. | [OFW-4.93 lv1 a:0x2F0D00-0x2F0D7C] |
| The function at 0x2F0CC4 gives 0 when the byte at +128 of the endpoint is not 0. | [OFW-4.93 lv1 a:0x2F0CC8-0x2F0CD4] |

## The endpoint and its peer

| Fact | Citation |
| --- | --- |
| The endpoint's init function stores its buffer size at +112. | [OFW-4.93 lv1 a:0x2EF650] [OFW-4.93 lv1 a:0x2EF68C] |
| `set_virtual_uart_param` sets only the parameters 0 to 2, and refuses the others. | [OFW-4.93 lv1 a:0x2F3CFC-0x2F3D08] [OFW-4.93 lv1 a:0x2F3DF0-0x2F3E04] |
| The endpoint holds its peer in a weak reference at +56, whose target is at +72. | [OFW-4.93 lv1 a:0x2EF734-0x2EF744] |
| One function links two endpoints as peers. | [OFW-4.93 lv1 a:0x2EFE6C-0x2EFEC0] |
| Another function unlinks two peers. | [OFW-4.93 lv1 a:0x2EFB50-0x2EFB60] |
| lv1's service code calls the link function. | [OFW-4.93 lv1 a:0x29A218] [OFW-4.93 lv1 a:0x2AA320] [OFW-4.93 lv1 a:0x2AA420] [OFW-4.93 lv1 a:0x2F5904] |
| The word at +8 is the reference count, in steps of 4. | [OFW-4.93 lv1 a:0x2BED58-0x2BED6C] [OFW-4.93 lv1 a:0x2BEE78-0x2BEE8C] |
| The port function puts a new endpoint in the port's slot, and releases the old one. | [OFW-4.93 lv1 a:0x2F1A0C-0x2F1A1C] |
| lv1's service code calls the port function. | [OFW-4.93 lv1 a:0x29A390] [OFW-4.93 lv1 a:0x2A99FC] |

## The 4.93 kernel's calls of `get_virtual_uart_param`

| Fact | Citation |
| --- | --- |
| The kernel's open function reads both buffer sizes with hypercall 165. | [OFW-4.93 lv2_kernel a:0x8000000000017708-0x8000000000017750] |
| The open function sends 165 with r4 = 3. | [OFW-4.93 lv2_kernel a:0x8000000000017714-0x8000000000017730] |
| The open function then sends 165 with r4 = 5. | [OFW-4.93 lv2_kernel a:0x8000000000017744-0x8000000000017750] |
| The open function stores the sizes in its port record only after r3 = 0. | [OFW-4.93 lv2_kernel a:0x8000000000017740] [OFW-4.93 lv2_kernel a:0x800000000001775c] |
| On the console, the kernel's records of its three ports hold the sizes of `GAME_OS_VIRTUAL_UART_PORTS`. | `VIRTUAL_UART_PORT_CAPTURE` |

## `set_virtual_uart_param`

| Fact | Citation |
| --- | --- |
| The 4.93 row of `VIRTUAL_UART_SET_PARAM_HANDLERS` holds the handler's address. | [OFW-4.93 lv1 a:0x2F4100] |
| The handler gives r3, r4 and r5 to the worker. | [OFW-4.93 lv1 a:0x2F4190-0x2F419C] |
| The handler returns the worker's r3, and writes no return slot. | [OFW-4.93 lv1 a:0x2F41A4] [OFW-4.93 lv1 a:0x2F4208] |
| The vector's entry zeroes the return slots. | [OFW-4.93 lv1 a:0x0C08] |
| The worker starts at 0x2F3C0C. It first refuses an r3 above `VIRTUAL_UART_PORT_MAX`. | [OFW-4.93 lv1 a:0x2F3C0C] [OFW-4.93 lv1 a:0x2F3C30] |
| The worker then reads the port's endpoint from the slot of r3 in the table at +152 of the virtual UART object. | [OFW-4.93 lv1 a:0x2F3C34-0x2F3CB8] |
| The worker refuses a slot with no endpoint. | [OFW-4.93 lv1 a:0x2F3CF4-0x2F3CF8] |
| The worker then refuses an r4 above `VIRTUAL_UART_SET_PARAM_MAX`. | [OFW-4.93 lv1 a:0x2F3CFC-0x2F3D08] [OFW-4.93 lv1 a:0x2F3DF0-0x2F3E04] |
| For the mask, the worker then refuses an r5 above `VIRTUAL_UART_INTERRUPT_MASK_MAX`. | [OFW-4.93 lv1 a:0x2F3F40-0x2F3F48] |
| The worker then stores r5 in the endpoint's field of r4. | [OFW-4.93 lv1 a:0x2F3D0C-0x2F3D4C] [OFW-4.93 lv1 a:0x2F3E58-0x2F3E94] [OFW-4.93 lv1 a:0x2F3F4C-0x2F3F8C] |
| The worker then calls each listener in the list at +48 of the endpoint. | [OFW-4.93 lv1 a:0x2F3D70-0x2F3DC4] |
| The worker then returns 0. | [OFW-4.93 lv1 a:0x2F3DC8-0x2F3DCC] |
| The endpoint constructor sets the two triggers and the mask to 0. | [OFW-4.93 lv1 a:0x2F1864] [OFW-4.93 lv1 a:0x2F18D4-0x2F18DC] |
| No other code stores to these three fields of an endpoint. | a search of the image for stores to +136, +144 and +152 of an endpoint |
| `get_virtual_uart_param` reads these three fields for the parameters 0 to 2. | [OFW-4.93 lv1 a:0x2F3670] [OFW-4.93 lv1 a:0x2F36F4] [OFW-4.93 lv1 a:0x2F3748] |

## The interrupt status

| Fact | Citation |
| --- | --- |
| The status function starts at 0x2F20E4. | [OFW-4.93 lv1 a:0x2F20E4] |
| The port function adds a listener to the endpoint that it puts in a port's slot. | [OFW-4.93 lv1 a:0x2F1A50-0x2F1A70] |
| The listener holds the virtual UART object and the status function. | [OFW-4.93 lv1 a:0x2F0F18-0x2F0F94] [OFW-4.93 lv1 a:0x3588C0] [OFW-4.93 lv1 a:0x349908] |
| The method that the worker calls is the listener's method. | [OFW-4.93 lv1 a:0x3625F0-0x362604] [OFW-4.93 lv1 a:0x3495A8] |
| The method calls the status function with the object and the endpoint. | [OFW-4.93 lv1 a:0x2F0AF4-0x2F0B38] |
| The port function's call is the only call of the listener's builder, and no word of the image holds the builder's descriptor. | [OFW-4.93 lv1 a:0x349728] |
| The builder claims the slot at +160 of the endpoint. When the slot holds a listener, it removes the new listener from the list again. | [OFW-4.93 lv1 a:0x2F0FBC-0x2F1058] |
| The other builders of the same form add their listener to an object that they make, and that object is no endpoint. | [OFW-4.93 lv1 a:0x209E5C-0x209ED4] [OFW-4.93 lv1 a:0x22E0B4-0x22E12C] [OFW-4.93 lv1 a:0x2F55D8-0x2F5668] |
| The status function acts only when the port's slot holds the endpoint. | [OFW-4.93 lv1 a:0x2F2128-0x2F2140] |
| The function sets `VIRTUAL_UART_STATUS_TX` when the endpoint has a peer with a reference, and the doubleword at +120 of the peer is not above the transmit trigger. | [OFW-4.93 lv1 a:0x2F21E0-0x2F2204] [OFW-4.93 lv1 a:0x2F2380-0x2F2384] |
| The function sets `VIRTUAL_UART_STATUS_RX` when the buffer size less the doubleword at +120 of the endpoint is not above the receive trigger. | [OFW-4.93 lv1 a:0x2F2208-0x2F2210] [OFW-4.93 lv1 a:0x2F233C-0x2F2348] |
| The function sets `VIRTUAL_UART_STATUS_DISCONNECT` when the endpoint has no peer with a reference. | [OFW-4.93 lv1 a:0x2F21B0-0x2F21C8] [OFW-4.93 lv1 a:0x2F21E8] [OFW-4.93 lv1 a:0x2F23A4] |
| The function sets `VIRTUAL_UART_STATUS_CONNECTED` when the endpoint has a peer with a reference. | [OFW-4.93 lv1 a:0x2F21F4-0x2F21FC] |
| The status function reads the port at +168 of the endpoint. It takes doubleword port / 64 of the shadow and bit 63 - port % 64, with bit 0 the least significant. | [OFW-4.93 lv1 a:0x2F2214-0x2F2248] |
| The worker of `set_virtual_uart_param` runs the status function after each call that succeeds, the mask call included. | [OFW-4.93 lv1 a:0x2F3FB0-0x2F4008] |
| When the byte at +128 of the endpoint is 0, and the status and the mask share a bit, the function sets the port's shadow bit. | [OFW-4.93 lv1 a:0x2F221C-0x2F224C] [OFW-4.93 lv1 a:0x2F217C-0x2F2184] [OFW-4.93 lv1 a:0x2F221C-0x2F2278] |
| The function gives the outlet to the event function when the count becomes 1. | [OFW-4.93 lv1 a:0x2F227C-0x2F2280] [OFW-4.93 lv1 a:0x2F2394-0x2F239C] |
| Otherwise, when the port's shadow bit is set, the function clears the bit. | [OFW-4.93 lv1 a:0x2F22DC-0x2F2334] |
| On the console, the kernel keeps a mask other than 0 for each of its ports. | `VIRTUAL_UART_PORT_MASK_CAPTURE` |

## `read_virtual_uart`

| Fact | Citation |
| --- | --- |
| The 4.93 row of `VIRTUAL_UART_READ_HANDLERS` holds the handler's address. | [OFW-4.93 lv1 a:0x2F429C] |
| The handler keeps r3, r4 and r5. | [OFW-4.93 lv1 a:0x2F42B0] [OFW-4.93 lv1 a:0x2F42D8-0x2F42DC] |
| The handler first refuses an r3 above `VIRTUAL_UART_PORT_MAX`. | [OFW-4.93 lv1 a:0x2F433C-0x2F4340] |
| The handler then refuses an r4 above `VIRTUAL_UART_READ_ADDRESS_MAX`. | [OFW-4.93 lv1 a:0x2F4344-0x2F4350] |
| The handler then reads the port's endpoint from the slot of r3 in the table at +152 of the virtual UART object. | [OFW-4.93 lv1 a:0x2F4354-0x2F43D4] |
| The handler refuses a slot with no endpoint. | [OFW-4.93 lv1 a:0x2F4410-0x2F4414] |
| The handler then looks up the memory region of r4 with the function at 0x2CE74C. | [OFW-4.93 lv1 a:0x2CE74C] [OFW-4.93 lv1 a:0x2F4418-0x2F4444] |
| The handler checks the region's class against the TOC slot at r2 - 5872, as `configure_virtual_uart_irq` does. | [OFW-4.93 lv1 a:0x2F4448-0x2F4458] |
| The handler then refuses a region with fewer than r5 bytes from r4 to its end. | [OFW-4.93 lv1 a:0x2F445C-0x2F446C] |
| The handler then refuses a region with no page array at +176. | [OFW-4.93 lv1 a:0x2F4470-0x2F4478] |
| For each page of the buffer, the handler gives the endpoint, the page's real address and the bytes left in the page to the read function. | [OFW-4.93 lv1 a:0x2F447C-0x2F44F4] |
| The handler stops after a read of 0 bytes, or when no byte is left. | [OFW-4.93 lv1 a:0x2F4500-0x2F4528] |
| The handler then stores the sum of the bytes in the return slot of r4, and returns 0. | [OFW-4.93 lv1 a:0x2F452C-0x2F4538] [OFW-4.93 lv1 a:0x2F45A0] |
| A refusal skips that store. | [OFW-4.93 lv1 a:0x2F4604-0x2F4614] |
| The vector's entry zeroes the return slots. | [OFW-4.93 lv1 a:0x0C08] |

## The read function

| Fact | Citation |
| --- | --- |
| The read function starts at 0x2F06C0. | [OFW-4.93 lv1 a:0x2F06C0] |
| The read function returns 7 when the byte at +128 of the endpoint is not 0. | [OFW-4.93 lv1 a:0x2F0740-0x2F074C] |
| The function copies the lesser of the bytes asked for and the doubleword at +120, the count of bytes that the buffer holds. | [OFW-4.93 lv1 a:0x2F0750-0x2F0770] |
| The function copies from the read pointer at +96, which wraps in the buffer at +104 of the size at +112. | [OFW-4.93 lv1 a:0x2F06D8-0x2F0710] [OFW-4.93 lv1 a:0x2F0780-0x2F07F0] |
| The function copies the bytes in the order that they came. | [OFW-4.93 lv1 a:0x2F0750-0x2F07F0] |
| After it copies one or more bytes, the function stores the new read pointer and count. | [OFW-4.93 lv1 a:0x2F07FC-0x2F0810] |
| After it copies one or more bytes, the function also calls the listeners of the endpoint and of its peer. | [OFW-4.93 lv1 a:0x2F0830-0x2F0940] |
| When the buffer holds no byte and the endpoint has a peer with a reference, the function returns 0 with 0 bytes read, and changes nothing. | [OFW-4.93 lv1 a:0x2F09F8-0x2F0A64] [OFW-4.93 lv1 a:0x2F0944-0x2F0948] |
| When the buffer holds no byte and the endpoint has no such peer, the handler returns `LV1_WRONG_STATE`, with r3 marked. | [OFW-4.93 lv1 a:0x2F0A68-0x2F0A70] [OFW-4.93 lv1 a:0x2F45E0-0x2F45F0] [OFW-4.93 lv1 a:0x2F464C-0x2F4658] |
| The endpoint write function at 0x2F0494 puts bytes in a receive buffer. | [OFW-4.93 lv1 a:0x2F0494] |
| `write_virtual_uart` calls the endpoint write function. | [OFW-4.93 lv1 a:0x2F2D90] |
| Four functions of lv1's own code call the endpoint write function. | [OFW-4.93 lv1 a:0x2F31B4] [OFW-4.93 lv1 a:0x2F53F0] [OFW-4.93 lv1 a:0x2F59DC] [OFW-4.93 lv1 a:0x2F775C] |
| One of these functions serves a write whose buffer lv1 translates through the function at 0x29D074. | [OFW-4.93 lv1 a:0x2F30A0] [OFW-4.93 lv1 a:0x29D074] [OFW-4.93 lv1 a:0x2A9DB8] [OFW-4.93 lv1 a:0x2A9E20] |

## A read of 0 bytes

| Fact | Citation |
| --- | --- |
| For r5 = 0, the handler gives one page with 0 bytes to the read function. | [OFW-4.93 lv1 a:0x2F447C-0x2F4528] |
| For 0 bytes, the read function copies no byte. | [OFW-4.93 lv1 a:0x2F0798] |
| After it copies no byte, the read function takes the path of an empty buffer. | [OFW-4.93 lv1 a:0x2F07F4-0x2F07F8] |
| After it copies no byte, the read function calls no listener. | [OFW-4.93 lv1 a:0x2F0830] |

## `write_virtual_uart`

| Fact | Citation |
| --- | --- |
| The 4.93 row of `VIRTUAL_UART_WRITE_HANDLERS` holds the handler's address. | [OFW-4.93 lv1 a:0x2F2AF4] |
| The handler keeps r3, r4 and r5. | [OFW-4.93 lv1 a:0x2F2B08] [OFW-4.93 lv1 a:0x2F2B2C-0x2F2B30] |
| The handler first refuses an r3 above `VIRTUAL_UART_PORT_MAX`. | [OFW-4.93 lv1 a:0x2F2B90-0x2F2B94] |
| The handler then refuses an r4 above `VIRTUAL_UART_WRITE_ADDRESS_MAX`. | [OFW-4.93 lv1 a:0x2F2B98-0x2F2BA4] |
| The handler then reads the port's endpoint from the slot of r3 in the table at +152 of the virtual UART object, and refuses a slot with no endpoint. | [OFW-4.93 lv1 a:0x2F2BA8-0x2F2C68] |
| The handler then looks up the memory region of r4 with the function at 0x2CE74C. | [OFW-4.93 lv1 a:0x2CE74C] [OFW-4.93 lv1 a:0x2F2C6C-0x2F2C98] |
| The handler checks the region's class. | [OFW-4.93 lv1 a:0x2F2C9C-0x2F2CAC] |
| The handler checks the r5 bytes from r4 to the region's end. | [OFW-4.93 lv1 a:0x2F2CB0-0x2F2CC0] |
| The handler checks the page array at +176. | [OFW-4.93 lv1 a:0x2F2CC4-0x2F2CCC] |
| The handler then refuses an endpoint with no peer that has a reference. | [OFW-4.93 lv1 a:0x2F2CF8-0x2F2D3C] [OFW-4.93 lv1 a:0x2F2F24-0x2F2F28] |
| For each page of the buffer, the handler gives the endpoint, the page's real address and the bytes left in the page to the write function. | [OFW-4.93 lv1 a:0x2F2D40-0x2F2D90] |
| The handler stops after a write of 0 bytes, or when no byte is left. | [OFW-4.93 lv1 a:0x2F2D9C-0x2F2DF0] |
| The handler then stores the sum of the bytes in the return slot of r4, and returns 0. | [OFW-4.93 lv1 a:0x2F2DF4-0x2F2E00] [OFW-4.93 lv1 a:0x2F2E68] |
| The return slot is the slot that `read_virtual_uart` writes. | [OFW-4.93 lv1 a:0x2F452C-0x2F4538] |
| The vector's entry zeroes the return slots. | [OFW-4.93 lv1 a:0x0C08] |
| When the write function returns 7 before it writes a byte, the handler returns `WRITE_VIRTUAL_UART_NO_PORT_R3`. | [OFW-4.93 lv1 a:0x2F2E9C-0x2F2EA0] |
| A failure of the write function other than 7, before it writes a byte, returns `LV1_WRONG_STATE` for 0x9FE5F901, or 0xFFFF8000 for other values. | [OFW-4.93 lv1 a:0x2F2EA4-0x2F2EC4] |
| A failure after the write function writes one or more bytes returns 0 with the sum in r4. | [OFW-4.93 lv1 a:0x2F2E94-0x2F2E98] |

## The write function

| Fact | Citation |
| --- | --- |
| When the endpoint has a peer with a reference, the write function at 0x2F0494 gives the peer to the function at 0x2F00F4. | [OFW-4.93 lv1 a:0x2F0494] [OFW-4.93 lv1 a:0x2F00F4] [OFW-4.93 lv1 a:0x2F04E4-0x2F0530] |
| The function at 0x2F00F4 copies the lesser of the bytes asked for and the free bytes of the peer's buffer: the size at +112 less the count at +120. | [OFW-4.93 lv1 a:0x2F0290-0x2F02BC] |
| The function at 0x2F00F4 copies to the write pointer at +88, which wraps in the buffer at +104. | [OFW-4.93 lv1 a:0x2F02C0-0x2F0318] |
| After it copies one or more bytes, the function stores the new write pointer and count. | [OFW-4.93 lv1 a:0x2F0324-0x2F0334] |
| After it copies one or more bytes, the function also calls the listeners of the peer. | [OFW-4.93 lv1 a:0x2F0354] [OFW-4.93 lv1 a:0x2F0358-0x2F03AC] |
| When the function at 0x2F00F4 writes one or more bytes, the write function then calls the listeners of the endpoint. | [OFW-4.93 lv1 a:0x2F053C-0x2F0544] [OFW-4.93 lv1 a:0x2F0548-0x2F059C] |
| When the endpoint has no such peer, or the function at 0x2F00F4 fails, the write function returns 7 when the byte at +128 of the endpoint is not 0, and 0x9FE5F901 when that byte is 0. | [OFW-4.93 lv1 a:0x2F0534-0x2F0538] [OFW-4.93 lv1 a:0x2F062C-0x2F0644] |
| The function at 0x2F00F4 calls the listeners of the peer after it copies bytes to the peer's receive buffer. | [OFW-4.93 lv1 a:0x2F0324-0x2F03AC] |

## The allocated region

| Fact | Citation |
| --- | --- |
| The worker of `allocate_memory` calls the region constructor. | [OFW-4.93 lv1 a:0x2DF244] |
| The region constructor stores the word of the TOC slot at r2 - 8096 at +72 of the region. | [OFW-4.93 lv1 a:0x2DEA48] [OFW-4.93 lv1 a:0x2DEAAC] [OFW-4.93 lv1 a:0x2CF474] [OFW-4.93 lv1 a:0x2CF4C4] |
| The TOC slot at r2 - 8096 holds the class that the slot at r2 - 5872 holds, which `read_virtual_uart` and `write_virtual_uart` check. | [OFW-4.93 lv1 a:0x358098] [OFW-4.93 lv1 a:0x358948] |
| The region constructor stores the region's page object at +176. | [OFW-4.93 lv1 a:0x2DEAE0-0x2DEAE8] |

## The service ports

| Fact | Citation |
| --- | --- |
| lv1 carries a process archive. | [OFW-4.93 lv1 a:0x400000-0x4000E4] |
| The second entry of the archive is `sysmgr_ss.fself`, lv1's system manager. | [OFW-4.93 lv1 a:0x400014-0x40001C] |
| The eighth entry of the archive is `ss_server3.fself`, which holds the dispatcher manager. | [OFW-4.93 lv1 a:0x40005C-0x400064] |
| The system manager gives process system call 0x10084 port 2 and a buffer of 2048 bytes. | [OFW-4.93 lv1 a:0x44CF04-0x44CF0C] [OFW-4.93 lv1 a:0x44CF24] |
| The dispatcher manager gives process system call 0x10084 the port that the secure loader code gives it, and a buffer of 4096 bytes. | [OFW-4.93 lv1 a:0x5BF1F8-0x5BF1FC] |
| The secure loader code gives the port 10. | [OFW-4.93 lv1 a:0x5B7E7C-0x5B7E80] |

## The kernel's reads of a service port

| Fact | Citation |
| --- | --- |
| The kernel reads each port through one function, which sends hypercall 162 with the port from its port record. | [OFW-4.93 lv2_kernel a:0x8000000000016b6c-0x8000000000016b7c] |
| The kernel's system manager loop opens port 2. | [OFW-4.93 lv2_kernel a:0x8000000000264388] |
| The loop reads a 16-byte message header. | [OFW-4.93 lv2_kernel a:0x8000000000264bb0-0x8000000000264bc0] |
| When lv1 reads 0 bytes, the kernel adds the value 2 to the port's interrupt mask with hypercall 164, and waits for the port's interrupt. | [OFW-4.93 lv2_kernel a:0x8000000000016b9c-0x8000000000016be0] [OFW-4.93 lv2_kernel a:0x8000000000016aa8-0x8000000000016ac8] |
| At the kernel's open, each service port has a transmit buffer size other than 0. | `VIRTUAL_UART_PORT_CAPTURE` |

## The dispatcher manager

| Fact | Citation |
| --- | --- |
| The secure loader code of `ss_server3.fself` asks the dispatcher manager for the partition's service port, port 10. | [OFW-4.93 lv1 a:0x5B7E44-0x5B7E80] |
| The dispatcher manager constructs the port with a buffer of 4096 bytes, through process system call 0x10084. | [OFW-4.93 lv1 a:0x5BF1F0-0x5BF1FC] [OFW-4.93 lv1 a:0x5CA8FC-0x5CA90C] |
| The receive loop calls one of two functions for a socket that has data. | [OFW-4.93 lv1 a:0x5BE5D4] [OFW-4.93 lv1 a:0x5BE5E8] |
| The port function reads the partition's packet, and sends it to a socket that it connects to the packet's service. | [OFW-4.93 lv1 a:0x5BD888] [OFW-4.93 lv1 a:0x5BDC88] |
| In other cases, the port function replies to the port with a return value alone. | [OFW-4.93 lv1 a:0x5BD980] [OFW-4.93 lv1 a:0x5BDAFC] |
| The service function reads a service's reply from such a socket, and writes it to the port. | [OFW-4.93 lv1 a:0x5BD3F0] [OFW-4.93 lv1 a:0x5BD524] [OFW-4.93 lv1 a:0x5BD540] |
| The service function's send function has no other caller. | a search of the image for calls to the send function |
| Two other socket write functions have no direct caller. Tables of function descriptors hold them. | [OFW-4.93 lv1 a:0x5D356C] [OFW-4.93 lv1 a:0x5D3674] |

## The dispatcher manager's requests

| Fact | Citation |
| --- | --- |
| The port function first reads a header of `DISPATCHER_HEADER_BYTES` bytes from the port. | [OFW-4.93 lv1 a:0x5BD8B4-0x5BD8E4] |
| The read function calls a loop that reads until it holds each byte that it asks for. | [OFW-4.93 lv1 a:0x5BF300-0x5BF318] [OFW-4.93 lv1 a:0x5BEFE0-0x5BF058] |
| The port function then looks up the service id at +4 of the header. | [OFW-4.93 lv1 a:0x5BD910-0x5BD920] |
| For a service id that the lookup does not find, the port function discards the request bytes. | [OFW-4.93 lv1 a:0x5BD930-0x5BD93C] |
| It then replies with a return value alone. | [OFW-4.93 lv1 a:0x5BD980] |
| When it cannot get a buffer for the larger of the two sizes in the header, the port function discards the request bytes. | [OFW-4.93 lv1 a:0x5BD994-0x5BD9D0] |
| It then replies with a return value alone. | [OFW-4.93 lv1 a:0x5BDAFC] |
| Otherwise the port function reads the request bytes, and sends them to a socket that it connects to the service. | [OFW-4.93 lv1 a:0x5BDA18-0x5BDA28] |
| The discard function reads pieces of at most 64 bytes until it holds each byte. | [OFW-4.93 lv1 a:0x5BD6A4-0x5BD71C] |
| The return value of a reply alone depends on the dispatcher manager's own state. | [OFW-4.93 lv1 a:0x5BD948-0x5BD97C] |
| The port function keeps the tag and the reply size of the request's header. | [OFW-4.93 lv1 a:0x5BDC08-0x5BDC18] [OFW-4.93 lv1 a:0x5BC98C-0x5BC9A8] |
| When the service replies, the service function writes a header to the port, and then the reply bytes that the header counts. | [OFW-4.93 lv1 a:0x5BD4FC-0x5BD540] |

## The kernel's first dispatcher request

| Fact | Citation |
| --- | --- |
| The kernel writes each port through one function, which sends hypercall 163 with the port from its port record. | [OFW-4.93 lv2_kernel a:0x8000000000016fc8-0x8000000000016fd8] |
| The dispatcher client's constructor sets the client's request count to 0 and its port to 10. | [OFW-4.93 lv2_kernel a:0x8000000000212408] [OFW-4.93 lv2_kernel a:0x8000000000212428] [OFW-4.93 lv2_kernel a:0x8000000000212440] |
| The send function gives the low word of the service id, the request size and the reply size to the header function. | [OFW-4.93 lv2_kernel a:0x80000000002131b0-0x8000000000213208] |
| For the class of the first request, both sizes are 0x38. | [OFW-4.93 lv2_kernel a:0x8000000000229c34] |
| The header function puts the request count in the word at +0, then increments the count. It puts the service id, the request size and the reply size in the words at +4, +8 and +12. | [OFW-4.93 lv2_kernel a:0x80000000002121f4-0x80000000002121fc] [OFW-4.93 lv2_kernel a:0x800000000021221c-0x8000000000212230] |
| The header function writes the 16 header bytes, then the request bytes. | [OFW-4.93 lv2_kernel a:0x8000000000212284-0x80000000002122ac] |
| The request bytes start with the request id and the service id, as big-endian doublewords. | [OFW-4.93 lv2_kernel a:0x8000000000212e10-0x8000000000212eac] |
| The constructor of the request object stores the request id at +8. | [OFW-4.93 lv2_kernel a:0x800000000022994c] [OFW-4.93 lv2_kernel a:0x8000000000229958] |
| The constructor of the request object stores the service id at +16. | [OFW-4.93 lv2_kernel a:0x8000000000229950] [OFW-4.93 lv2_kernel a:0x800000000022995c] |

## The reply to the kernel's first request

| Fact | Citation |
| --- | --- |
| The dispatcher manager's map gives service 0x19000 the socket address 0x24. | [OFW-4.93 lv1 a:0x5D7100-0x5D710C] |
| The builder of the map reads that table. | [OFW-4.93 lv1 a:0x5BECDC-0x5BED50] |
| `ss_server2.fself` binds a socket to that address and listens on it. | [OFW-4.93 lv1 a:0x56C484-0x56C4A0] [OFW-4.93 lv1 a:0x58CF48-0x58CFBC] |
| The request class reads the request bytes from the buffer. | [OFW-4.93 lv1 a:0x58DF7C-0x58DFB4] |
| The class then runs its handler. | [OFW-4.93 lv1 a:0x58DFB8-0x58DFD4] |
| The class then writes its reply fields over the request bytes in the same buffer. | [OFW-4.93 lv1 a:0x58E044-0x58E07C] |
| For request 0x19002, the handler stores its worker's return value as the status. | [OFW-4.93 lv1 a:0x56CC5C-0x56CC6C] |
| The worker builds the 16 data bytes with the isolated SPU module `aim_spu_module.self`. | [OFW-4.93 lv1 a:0x593850] [OFW-4.93 lv1 a:0x56E5C8-0x56E5E4] |
| The module reads data of the console that another request gives. | [OFW-4.93 lv1 a:0x56E454-0x56E46C] |
| The class writes the status word at `DISPATCHER_REPLY_STATUS_OFFSET`. | [OFW-4.93 lv1 a:0x58D67C-0x58D6A8] |
| The class writes the 16 data bytes at `DISPATCHER_REPLY_DATA_OFFSET`. | [OFW-4.93 lv1 a:0x56D234-0x56D248] |
| The kernel's base unmarshal refuses a reply whose doubleword at +0 is neither the request id nor 0x18004. | [OFW-4.93 lv2_kernel a:0x8000000000212d18-0x8000000000212d40] |
| The kernel keeps the status word at +16 of the reply at +24 of the request object. | [OFW-4.93 lv2_kernel a:0x8000000000212d44-0x8000000000212d6c] |
| The kernel reads the 16 data bytes at +40 of the reply. | [OFW-4.93 lv2_kernel a:0x8000000000229ab0-0x8000000000229b38] |
| On the console, the kernel's cache object holds the status and the data bytes of `GAME_OS_DISPATCHER_REPLIES`. | `DISPATCHER_REPLY_CAPTURE` |

## The kernel's request for random bytes

| Fact | Citation |
| --- | --- |
| The request object's constructor puts the request id at +8 and the service id at +16. | [OFW-4.93 lv2_kernel a:0x8000000000227fa4-0x8000000000227fdc] |
| The class unmarshal copies the 24 reply bytes at +40 to the caller's buffer. | [OFW-4.93 lv2_kernel a:0x8000000000227fe0-0x80000000002280dc] |
| The caller keeps the first 20 bytes as the seed of the kernel's random number generator. | [OFW-4.93 lv2_kernel a:0x8000000000228424-0x800000000022858c] [OFW-4.93 lv2_kernel a:0x8000000000228600-0x8000000000228718] [OFW-4.93 lv2_kernel a:0x8000000000228788-0x80000000002287d0] |
| The kernel's request function returns the status word that it keeps. | [OFW-4.93 lv2_kernel a:0x80000000002283b8-0x80000000002283ec] |
| The caller keeps the seed only when that status is 0. | [OFW-4.93 lv2_kernel a:0x8000000000228470-0x800000000022847c] |
| The dispatcher manager's map gives service 0x5000 the socket address 0x23. | [OFW-4.93 lv1 a:0x5D70D0-0x5D70DC] |
| A process of lv1 binds a socket to that address. | [OFW-4.93 lv1 a:0x4EA9AC-0x4EA9C8] |
| The process has a class for request 0x5003. | [OFW-4.93 lv1 a:0x506C10-0x506C3C] |
| The class keeps the address of the 24 bytes at +40 of the request buffer. | [OFW-4.93 lv1 a:0x5076A4-0x5076E8] [OFW-4.93 lv1 a:0x5279C4] |
| The handler stores its worker's return value as the status. | [OFW-4.93 lv1 a:0x508D60-0x508D84] |
| The worker writes the 24 bytes at that address. | [OFW-4.93 lv1 a:0x50B490-0x50B550] |
| The worker writes the 24 bytes only on a path where it returns 0. | [OFW-4.93 lv1 a:0x50B51C] [OFW-4.93 lv1 a:0x50B534-0x50B558] |
| When process system call 0x100C1 gives 1 for the keys `ss`, `fw`, `dummy` and `rnd`, the worker takes the bytes from a generator that it seeds from the time base. | [OFW-4.93 lv1 a:0x50BB98-0x50BC44] [OFW-4.93 lv1 a:0x529864-0x5298A0] [OFW-4.93 lv1 a:0x50B4BC-0x50B50C] |
| Otherwise, the worker takes the bytes from the isolated SPU module `sb_iso_spu_module.self`. | [OFW-4.93 lv1 a:0x51D674-0x51D718] [OFW-4.93 lv1 a:0x51DAD0-0x51DAE8] [OFW-4.93 lv1 a:0x53F6F8-0x53F70C] |
| The function that takes the 24 bytes from the module's result logs as `sbm_get_rnd`. | [OFW-4.93 lv1 a:0x51DA00-0x51DA84] [OFW-4.93 lv1 a:0x53F6A8-0x53F6F4] |

## The kernel's identity request

| Fact | Citation |
| --- | --- |
| The kernel's marshal for request 0x19004 writes the 8 bytes at +50 of the object to +40 of the request bytes. | [OFW-4.93 lv2_kernel a:0x8000000000229ecc-0x8000000000229f14] |
| The `ss_server2` class for request 0x19004 keeps an 8-byte field at +50. | [OFW-4.93 lv1 a:0x56CA14-0x56CA3C] |
| The server calls slot 9 of the class's table, which holds the handler. | [OFW-4.93 lv1 a:0x58DFC4] [OFW-4.93 lv1 a:0x5986E4] [OFW-4.93 lv1 a:0x59CCE8] |
| The handler gives the field to its worker, and stores the worker's return value as the status. | [OFW-4.93 lv1 a:0x56D314-0x56D338] |
| The worker runs function 3 of the isolated SPU module that builds the data of request 0x19002. | [OFW-4.93 lv1 a:0x56DC18-0x56DC2C] [OFW-4.93 lv1 a:0x56E1A4] [OFW-4.93 lv1 a:0x56E230-0x56E240] [OFW-4.93 lv1 a:0x56DAF0] |
| The worker returns 0 only when each of its three steps returns 0. | [OFW-4.93 lv1 a:0x56D688-0x56D6E8] [OFW-4.93 lv1 a:0x56D70C] |
| The worker's last step returns 0 only when it copies the 8 data bytes. | [OFW-4.93 lv1 a:0x56D964-0x56D99C] [OFW-4.93 lv1 a:0x56DD50-0x56DD84] |
| The kernel's checks of the data of request 0x19002 compare data bytes 8 to 15, as one big-endian doubleword, with the product codes 0x81 and 0x82. | [OFW-4.93 lv2_kernel a:0x8000000000229fb0-0x800000000022a008] [OFW-4.93 lv2_kernel a:0x800000000022a024-0x800000000022a07c] |
| One other kernel function compares the product code halfword with 0x85, 0x87, 0x89 and 0x8C. | [OFW-4.93 lv2_kernel a:0x80000000000a1df4-0x80000000000a1e14] |

## The system manager

| Fact | Citation |
| --- | --- |
| The system manager's boot function for a partition first calls the port function. | [OFW-4.93 lv1 a:0x44E990] |
| The port function constructs port 2 of the partition's virtual UART with a buffer of 2048 bytes, through process system call 0x10084. | [OFW-4.93 lv1 a:0x44CF04-0x44CF24] [OFW-4.93 lv1 a:0x464BC8-0x464BD8] |
| The port function then opens the port's peer as a file, keeps the descriptor, and gives the descriptor a receive function. | [OFW-4.93 lv1 a:0x44CF58-0x44CF9C] |
| The boot function then activates the partition's logical PU. | [OFW-4.93 lv1 a:0x44E9B8] |
| The boot function then tells two other services that the boot is done. That step does not use the descriptor. | [OFW-4.93 lv1 a:0x44E9E8] [OFW-4.93 lv1 a:0x44B26C-0x44B2AC] |
| Four functions of the image read the descriptor: the send function, the receive function, one request handler and the teardown function. | a search of the image for reads of the descriptor |
| The send function writes a 16-byte header and a payload. | [OFW-4.93 lv1 a:0x44C4C4] [OFW-4.93 lv1 a:0x44C544-0x44C558] |
| The receive function reads a header and a payload. It then calls the request handler of the header's service id through a table. | [OFW-4.93 lv1 a:0x44CD54] [OFW-4.93 lv1 a:0x44CD80-0x44CE44] [OFW-4.93 lv1 a:0x46FD60-0x46FF4C] |
| One request handler writes more bytes after its reply. | [OFW-4.93 lv1 a:0x44DF70-0x44DF7C] [OFW-4.93 lv1 a:0x44DFEC-0x44DFF8] |
| The teardown function closes the descriptor and destructs the port. | [OFW-4.93 lv1 a:0x44CE60-0x44CEC8] |
| The send function sends a command, service id 3, when the system manager stops the partition. | [OFW-4.93 lv1 a:0x44CC10-0x44CC1C] [OFW-4.93 lv1 a:0x44F54C] |
| The send function sends an external event, service id 4, for a power or thermal event. | [OFW-4.93 lv1 a:0x44CC80-0x44CC8C] [OFW-4.93 lv1 a:0x452FE8-0x452FFC] |
| Each other call of the send function is a reply from a request handler that the receive function calls. | a search of the image for calls to the send function |
| Linux gives the same direction for each of these service ids. | Linux `drivers/ps3/ps3-sys-manager.c`, `enum ps3_sys_manager_service_id` |
| Linux gives the codes 3, 4, 7 and 8 of the events. | Linux `drivers/ps3/ps3-sys-manager.c`, `enum ps3_sys_manager_event` |

## The system manager's requests

| Fact | Citation |
| --- | --- |
| The image `sysmgr_ss.fself` is fake-signed, and its two segments are plaintext in lv1's image. Its SCE header gives a header size of 0x480. | [OFW-4.93 lv1 a:0x4218C0-0x4218D4] |
| Its ELF program headers place the code at vaddr 0x80000000, at a:0x431D40. | [OFW-4.93 lv1 a:0x421990-0x4219FC] |
| Its ELF program headers place the data at vaddr 0xC0000000, at a:0x471D40, with 0xCE88 bytes in the file of 0xDD58 bytes in memory. | [OFW-4.93 lv1 a:0x421990-0x4219FC] |
| The entry descriptor gives the TOC 0xC0012F40. | [OFW-4.93 lv1 a:0x472FF0-0x472FFC] |
| The receive function first fills a header with the version 1, the size 16 and 0 in each other field. | [OFW-4.93 lv1 a:0x44CD60-0x44CD7C] [OFW-4.93 lv1 a:0x44BA78-0x44BAA8] |
| The receive function then reads `SYSTEM_MANAGER_HEADER_BYTES` bytes over the header with one read, process system call 9. | [OFW-4.93 lv1 a:0x44CD80-0x44CD94] [OFW-4.93 lv1 a:0x468DB0-0x468DBC] |
| A read that returns another count ends the function with no handler. | [OFW-4.93 lv1 a:0x44CDB0-0x44CDB4] |
| The receive function then reads the payload bytes that `system_manager_payload_read` gives, in a loop of reads. | [OFW-4.93 lv1 a:0x44CDDC-0x44CE10] |
| The receive function then calls the request handler of `system_manager_handler_index` through the table. | [OFW-4.93 lv1 a:0x44CE14-0x44CE44] |
| The table at TOC slot r2 - 29520 holds vaddr 0x8003E020, which is a:0x46FD60. | [OFW-4.93 lv1 a:0x47D930-0x47D934] |
| The kernel's function at 0x80000000002646D8 sends a request of service id 9 with 8 payload bytes, in one write of 24 bytes. | [OFW-4.93 lv2_kernel a:0x80000000002646d8] [OFW-4.93 lv2_kernel a:0x80000000002646e0-0x800000000026471c] |
| The kernel's function stores 1 in payload byte 0 and its r4 in payload byte 1. It stores no other payload byte. | [OFW-4.93 lv2_kernel a:0x80000000002646e0-0x800000000026471c] |

## The system manager's replies

| Fact | Citation |
| --- | --- |
| Entry 9 of the table holds the descriptor of the handler at 0x44DE84. | [OFW-4.93 lv1 a:0x46FDA8-0x46FDAC] [OFW-4.93 lv1 a:0x44DE84] [OFW-4.93 lv1 a:0x477760-0x47776C] |
| The handler reads payload byte 1. | [OFW-4.93 lv1 a:0x44DEA0-0x44DEC4] |
| For the value 2, the handler replies with service id 0x0B and 16 payload bytes. | [OFW-4.93 lv1 a:0x44DF0C-0x44DF24] |
| The function at 0x44BAF4 builds these payload bytes. Byte 0 is 2 and byte 3 is 0. | [OFW-4.93 lv1 a:0x44BAF4-0x44BB14] |
| Payload bytes 1 and 2 are bytes 2 and 3 at vaddr 0xC000D35B. | [OFW-4.93 lv1 a:0x45242C-0x452440] [OFW-4.93 lv1 a:0x47E1B8-0x47E1BC] |
| Payload bytes 4 to 7 are the word at vaddr 0xC000D2D8. | [OFW-4.93 lv1 a:0x44DEF4] [OFW-4.93 lv1 a:0x44DF08] [OFW-4.93 lv1 a:0x47DA48-0x47DA4C] |
| Payload bytes 8 to 15 are the doubleword at +96 of the current partition's state object, or 0 with no such object. | [OFW-4.93 lv1 a:0x44DEE0-0x44DEF0] [OFW-4.93 lv1 a:0x44F780-0x44F7A0] |
| Both vaddrs are past the 0xCE88 file bytes of the data segment. | [OFW-4.93 lv1 a:0x421990-0x4219FC] |
| The system controller setup stores the word at 0xC000D2D8. | [OFW-4.93 lv1 a:0x453DE4-0x453DF8] |
| The word is bytes 4 to 7 of a reply of the system controller on `/dev/sc1`. | [OFW-4.93 lv1 a:0x4547E8-0x454810] [OFW-4.93 lv1 a:0x453C38-0x453C4C] |
| The partition's constructor sets +96 to 7 when a byte of system manager state is 0. | [OFW-4.93 lv1 a:0x4501BC-0x4501FC] |
| Payload bytes 1 and 2 hold the byte at +24 of that object and a byte of system manager state. | [OFW-4.93 lv1 a:0x44F3D0-0x44F3DC] |
| The constructor sets +24 to 1. | [OFW-4.93 lv1 a:0x4501D4] |
| On the console, the kernel's system manager object holds bytes 1, 2 and 4 to 15 of the reply. | `SYSTEM_MANAGER_REPLY_CAPTURE` |
| For the value 1, the handler replies with service id 0x0A and 8 payload bytes. It then writes the bytes that the system manager keeps for the partition. | [OFW-4.93 lv1 a:0x44DF2C-0x44DFC8] |
| Payload byte 0 is the request's payload byte 1. | [OFW-4.93 lv1 a:0x44DF58] |
| Payload byte 1 is 0. | [OFW-4.93 lv1 a:0x44DF38] |
| Payload bytes 2 and 3 are the low halfword of the count at vaddr 0xC000D1A0. | [OFW-4.93 lv1 a:0x44DF44] [OFW-4.93 lv1 a:0x44DF54] |
| Payload bytes 4 to 7 are 0. | [OFW-4.93 lv1 a:0x44DF5C] |
| The handler's r7 is the count. The handler writes the count's bytes from the buffer whose address is at vaddr 0xC000D1A8. | [OFW-4.93 lv1 a:0x44DF64-0x44DFC8] |
| The init stores the address of a 1536-byte buffer at vaddr 0xC000D1A8. | [OFW-4.93 lv1 a:0x44CFC0-0x44CFF8] |
| The TOC slots r2 - 29456 and r2 - 29464 hold these vaddrs. | [OFW-4.93 lv1 a:0x47D968-0x47D974] |
| The init calls the system controller setup, and then stores the count. | [OFW-4.93 lv1 a:0x44B164-0x44B170] |
| The setup clears the 256 bytes of the block at vaddr 0xC000D35B. It fills them only when bit 0 of the word at vaddr 0xC000D2D8 is set. | [OFW-4.93 lv1 a:0x453E40-0x453E64] |
| On the console, the word at vaddr 0xC000D2D8 is 4. | `SYSTEM_MANAGER_REPLY_CAPTURE` |
| The init sets the count to byte 5 of the block only when that byte is not above `SYSTEM_MANAGER_INIT_STORED_MAX`. | [OFW-4.93 lv1 a:0x44CFE0] [OFW-4.93 lv1 a:0x4527D0-0x452800] |
| Only the handler of a request of service id 0x0A sets another count. | [OFW-4.93 lv1 a:0x44D448-0x44D470] |
| The kernel sends that request from `sys_sm_shutdown`. | [OFW-4.93 lv2_kernel a:0x800000000000aae8] |
| The reply takes each byte that it writes from the count. | [OFW-4.93 lv1 a:0x44DFA4-0x44DFAC] |
| On the console, the count that the kernel kept is 1536. | `SYSTEM_MANAGER_REPLY_CAPTURE` |

## The tag of a system manager reply

| Fact | Citation |
| --- | --- |
| The receive function gives the request's tag to the request handler. | [OFW-4.93 lv1 a:0x44CE30] |
| The handler of service id 9 gives the tag to the send function for its reply. | [OFW-4.93 lv1 a:0x44DEA8] [OFW-4.93 lv1 a:0x44DF10] |
| For the value 1 of payload byte 1, the handler gives the tag in its r4 to the send function. | [OFW-4.93 lv1 a:0x44DF34] [OFW-4.93 lv1 a:0x44DF60] |
| The send function gives the tag to the header function at 0x44BA78. | [OFW-4.93 lv1 a:0x44BA78] [OFW-4.93 lv1 a:0x44C4E0] [OFW-4.93 lv1 a:0x44C510] |
| The header function stores the tag in the word at +12 of the header. | [OFW-4.93 lv1 a:0x44BA88] |
