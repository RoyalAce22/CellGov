# The device bus hypercalls

The facts of the device bus hypercalls: `open_device`, `close_device`,
`allocate_device_dma_region`, `free_device_dma_region`,
`map_device_dma_region`, `unmap_device_dma_region`,
`map_device_mmio_region`, `unmap_device_mmio_region`,
`allocate_io_segment`, `release_io_segment` and `put_iopte`, and the
lv1 structures behind them. The facts come from the 4.93 `lv1.self` and
the 4.93 LV2 kernel, decrypted offline and read with
`cellgov dev disasm`, and from captures of the reference console. The
repository holds no byte of either image. The ABI facts are in
`cellgov_ps3_abi::lv1::device_bus`, and the handlers are in the device
bus group of `cellgov_lv1`. The access check that each call runs first
is in [network.md](network.md), section `The access check`.

## `open_device`

| Fact | Citation |
| --- | --- |
| The handler starts at 0x305A38. | [OFW-4.93 lv1 a:0x305A38] |
| The handler refuses a bus id above `OPEN_DEVICE_BUS_MAX` with `OPEN_DEVICE_BUS_RANGE_R3`. | [OFW-4.93 lv1 a:0x305AC8-0x305ACC] |
| The handler calls the open function at 0x2375B0 with the caller's partition, r3, r4 and r5. | [OFW-4.93 lv1 a:0x2375B0] [OFW-4.93 lv1 a:0x305A4C-0x305A68] [OFW-4.93 lv1 a:0x305AD0-0x305AEC] |
| The handler returns the r3 of the open function and writes no return slot. | [OFW-4.93 lv1 a:0x305AF0] [OFW-4.93 lv1 a:0x305B58] |
| The vector's entry zeroes the return slots. | [OFW-4.93 lv1 a:0x0C08] |

## The open function

| Fact | Citation |
| --- | --- |
| The open function refuses a bus id other than 1, 2, 3 and 4 with `OPEN_DEVICE_NO_BUS_R3`. | [OFW-4.93 lv1 a:0x2375C0-0x2375E8] [OFW-4.93 lv1 a:0x237714-0x237754] |
| The open function then looks up the device. | [OFW-4.93 lv1 a:0x2375EC-0x2375F4] |
| When the lookup finds no device, the open function returns `OPEN_DEVICE_NO_DEVICE_R3`. | [OFW-4.93 lv1 a:0x237600] [OFW-4.93 lv1 a:0x237780-0x237790] |
| For bus 1, the open function takes a path of its own for each of the devices 0, 1 and 2. | [OFW-4.93 lv1 a:0x237604-0x237608] [OFW-4.93 lv1 a:0x237658-0x23765C] [OFW-4.93 lv1 a:0x237758-0x237764] |

## The open of bus 1 device 0

| Fact | Citation |
| --- | --- |
| The lookup for bus 1 reads device 0 from slot 0 of the system bus object. | [OFW-4.93 lv1 a:0x236594-0x2365AC] [OFW-4.93 lv1 a:0x236648-0x236658] [OFW-4.93 lv1 a:0x235D88-0x235DA0] [OFW-4.93 lv1 a:0x235DC8-0x235DE8] [OFW-4.93 lv1 a:0x22B838-0x22B844] |
| lv1's init fills slot 0 of the system bus object. | [OFW-4.93 lv1 a:0x3A9924-0x3A9948] |
| lv1's init then gives device 0 two MMIO regions. | [OFW-4.93 lv1 a:0x3A993C-0x3A9968] |
| The 4.93 kernel maps these two MMIO regions after its open of the device. | [OFW-4.93 lv2_kernel a:0x800000000009370C-0x8000000000093734] |
| The device's constructor sets its method table. | [OFW-4.93 lv1 a:0x22DDC0-0x22DDD4] [OFW-4.93 lv1 a:0x353480-0x353484] |
| The open entry of the method table calls the table's entry at +16 and sign-extends its r3. | [OFW-4.93 lv1 a:0x35C890-0x35C894] [OFW-4.93 lv1 a:0x32FA48-0x32FA4C] [OFW-4.93 lv1 a:0x35C888-0x35C88C] [OFW-4.93 lv1 a:0x32D4F8-0x32D4FC] [OFW-4.93 lv1 a:0x226058-0x22608C] |
| The entry at +16 holds the device's lock and returns `LV1_BUSY` when the open flag at +108 is set. | [OFW-4.93 lv1 a:0x2280A0-0x2280AC] |
| Otherwise the entry at +16 keeps the caller's partition at +112, sets the open flag and returns 0. | [OFW-4.93 lv1 a:0x2280B0-0x2280BC] |
| No step of the entry at +16 reads r5. | [OFW-4.93 lv1 a:0x228078-0x2280D4] |
| The open function calls the entry with the bus 1 lock held. | [OFW-4.93 lv1 a:0x237660-0x2376BC] |
| The open function returns a nonzero r3 of the entry zero-extended. | [OFW-4.93 lv1 a:0x2376C0-0x2376C8] |
| After a 0 from the entry, the open function runs the open hook at 0x23E2F8. | [OFW-4.93 lv1 a:0x23E2F8] [OFW-4.93 lv1 a:0x237794-0x2377B0] |
| The open hook gives the global object at +16 a 288-byte object of its own and stores to a register block. | [OFW-4.93 lv1 a:0x23E174-0x23E1F8] [OFW-4.93 lv1 a:0x242860-0x2428F4] |
| When the open hook fails, the open function closes the device again and returns the hook's status zero-extended. | [OFW-4.93 lv1 a:0x2377B4-0x2377D8] |
| When the open hook succeeds, the open function returns 0. | [OFW-4.93 lv1 a:0x2377A8] |

## The open hook of bus 1 device 0

| Fact | Citation |
| --- | --- |
| The open hook fails when the object at +16 is absent. | [OFW-4.93 lv1 a:0x23E2F8-0x23E31C] |
| The open hook fails when an earlier hook already gave that object its state 2. | [OFW-4.93 lv1 a:0x23E33C-0x23E348] |
| The open hook fails when the 288-byte allocation fails. | [OFW-4.93 lv1 a:0x23E19C-0x23E1B8] |
| The open hook fails when the first byte of the object is not 0 or 1. | [OFW-4.93 lv1 a:0x23E194-0x23E1A8] [OFW-4.93 lv1 a:0x242890-0x2428A4] |
| The open hook fails in no other case. | [OFW-4.93 lv1 a:0x23E2F8-0x23E31C] [OFW-4.93 lv1 a:0x23E33C-0x23E348] [OFW-4.93 lv1 a:0x23E19C-0x23E1B8] [OFW-4.93 lv1 a:0x23E194-0x23E1A8] |
| Another lv1 path runs the same hook with the field at +8 of the global object. | [OFW-4.93 lv1 a:0x247164-0x247170] |

## The 4.93 kernel's call of `open_device`

| Fact | Citation |
| --- | --- |
| The 4.93 kernel opens device 0 of bus 1 with r5 = 0. | [OFW-4.93 lv2_kernel a:0x8000000000095704-0x8000000000095718] |
| The caller of that open does not test the result. | [OFW-4.93 lv2_kernel a:0x80000000000936F0-0x800000000009370C] |

## The open of bus 1 device 1

| Fact | Citation |
| --- | --- |
| The lookup reads device 1 from slot 3 of the system bus object. | [OFW-4.93 lv1 a:0x235DA4-0x235DAC] [OFW-4.93 lv1 a:0x235DC8-0x235DE8] |
| lv1's init fills slot 3 with the constructor of slot 0, which sets the method table of device 0. | [OFW-4.93 lv1 a:0x3A9A4C-0x3A9A70] [OFW-4.93 lv1 a:0x3A9758-0x3A9780] |
| The open function does not call the open entry of device 1. | [OFW-4.93 lv1 a:0x237758-0x23775C] |
| The open function calls the open of the controller in slot 0 of an array with the caller's partition, and returns that open's r3 zero-extended. | [OFW-4.93 lv1 a:0x2377DC-0x2377F0] [OFW-4.93 lv1 a:0x23D0F8-0x23D104] |
| lv1's init makes the controller for slot 3 and stores it in slot 0 of the array. | [OFW-4.93 lv1 a:0x23DA60-0x23DAC4] [OFW-4.93 lv1 a:0x23DBC8-0x23DBD0] |
| A later init step keeps the device of slot 3 in the controller. | [OFW-4.93 lv1 a:0x3AB040-0x3AB068] |
| The controller's open holds the controller's lock and calls the device's entry at +16 with the partition. | [OFW-4.93 lv1 a:0x23DC54-0x23DC74] |
| The entry at +16 of device 1 is the open entry of device 0. | [OFW-4.93 lv1 a:0x2280A0-0x2280BC] |
| When the entry at +16 fails, the controller's open returns the entry's r3 sign-extended. | [OFW-4.93 lv1 a:0x23DC78-0x23DCBC] |
| Otherwise the controller's open asks the device's entry at +48 whether the partition holds the device open. | [OFW-4.93 lv1 a:0x23DCC0-0x23DCE0] |
| The entry at +48 returns 1 when the open flag is set and the stored partition is the caller's. | [OFW-4.93 lv1 a:0x228120-0x228144] |
| A 0 from the entry at +48 gives -5. | [OFW-4.93 lv1 a:0x23DCE4-0x23DCF4] |
| After a 1, the controller's open sets the controller's state word to 2 and returns 0. | [OFW-4.93 lv1 a:0x23DD14-0x23DD28] |
| When the state word is 3, the controller's open first writes the controller's registers. | [OFW-4.93 lv1 a:0x23DD2C-0x23DD94] |

## The open of bus 1 device 2

| Fact | Citation |
| --- | --- |
| The lookup reads device 2 from slot 4 of the system bus object. | [OFW-4.93 lv1 a:0x235DB0-0x235DB8] |
| lv1's init fills slot 4 with the constructor of slot 0. | [OFW-4.93 lv1 a:0x3A9AA0-0x3A9AC4] |
| The open function calls the open of the controller in slot 1 of the array. | [OFW-4.93 lv1 a:0x237760-0x23777C] |
| lv1's init makes the controller in slot 1 of the array for slot 4. | [OFW-4.93 lv1 a:0x23DB28-0x23DB54] [OFW-4.93 lv1 a:0x23DBD4-0x23DBDC] |

## The busy answer of the open function

| Fact | Citation |
| --- | --- |
| The device's open entry returns -9. | [OFW-4.93 lv1 a:0x2280A4] |
| For device 0 of bus 1, the open function clears the high word of the -9. | [OFW-4.93 lv1 a:0x2376C4] |
| For device 1 of bus 1, the controller's open returns the -9, and the open function clears its high word. | [OFW-4.93 lv1 a:0x23DC9C] [OFW-4.93 lv1 a:0x2377EC] |
| For device 2 of bus 1, the open function clears the high word of the -9. | [OFW-4.93 lv1 a:0x237778] |

## `close_device`

| Fact | Citation |
| --- | --- |
| The handler starts at 0x306EEC. | [OFW-4.93 lv1 a:0x306EEC] |
| The handler refuses a bus id above `OPEN_DEVICE_BUS_MAX` with `CLOSE_DEVICE_BUS_RANGE_R3`. | [OFW-4.93 lv1 a:0x306F74-0x306F78] [OFW-4.93 lv1 a:0x30701C-0x30702C] |
| The handler calls the close function at 0x2373B0 with the caller's partition, r3 and r4. | [OFW-4.93 lv1 a:0x2373B0] [OFW-4.93 lv1 a:0x306F7C-0x306F94] |
| The handler returns the r3 of the close function and writes no return slot. | [OFW-4.93 lv1 a:0x306F98] [OFW-4.93 lv1 a:0x307000] |
| The vector's entry zeroes the return slots. | [OFW-4.93 lv1 a:0x0C08] |

## The close function

| Fact | Citation |
| --- | --- |
| The close function first runs the access check. | [OFW-4.93 lv1 a:0x2363E0] [OFW-4.93 lv1 a:0x2373E4-0x2373EC] |
| The close function zero-extends a failed status of the access check, and sets bit (mark + 31) for a mark other than 0. | [OFW-4.93 lv1 a:0x237520-0x237540] |
| The close function then looks up the device, and the lookup finds the device that the access check found. | [OFW-4.93 lv1 a:0x2373F0-0x237408] |
| For bus 1, the close function takes a path of its own for each of the devices 0, 1 and 2. | [OFW-4.93 lv1 a:0x23740C-0x237410] [OFW-4.93 lv1 a:0x237458-0x23745C] [OFW-4.93 lv1 a:0x2374F8-0x237504] |
| For each other device, the close function calls the close entry at +32 of the device's method table with the partition, and returns its r3 zero-extended. | [OFW-4.93 lv1 a:0x237414-0x237434] |

## The close of bus 1 device 0

| Fact | Citation |
| --- | --- |
| The close function holds the lock at +40 of the network device's global object. | [OFW-4.93 lv1 a:0x237460-0x237498] |
| The close function runs the close hook at 0x23E240 with the global object and the object at +16. | [OFW-4.93 lv1 a:0x23E240] [OFW-4.93 lv1 a:0x23749C-0x2374A4] |
| A nonzero status of the close hook is the answer, zero-extended, and the device stays open. | [OFW-4.93 lv1 a:0x2374A8-0x2374B0] |
| After a 0 from the close hook, the close function calls the device's close entry with the partition. It returns 0, or the entry's nonzero r3 zero-extended. | [OFW-4.93 lv1 a:0x237544-0x237578] |

## The close hook of the network device

| Fact | Citation |
| --- | --- |
| An absent object at +16 gives -6. | [OFW-4.93 lv1 a:0x23E240-0x23E264] |
| A state word at +8 other than 2 gives 0 and changes nothing. | [OFW-4.93 lv1 a:0x23E268-0x23E278] |
| A state word of 2 leads to the teardown at 0x23DFA8 on each path. | [OFW-4.93 lv1 a:0x23DFA8] [OFW-4.93 lv1 a:0x23E294-0x23E2F4] |

## The teardown steps of the network device

| Fact | Citation |
| --- | --- |
| The teardown first calls a stop function. | [OFW-4.93 lv1 a:0x23DFA8-0x23DFD8] |
| The stop function fails with -24 only when a poll of a hardware register stops after 1000 tries. | [OFW-4.93 lv1 a:0x243924-0x243968] [OFW-4.93 lv1 a:0x2439C4] |
| On a failure of the stop function, the teardown returns the status, and the state word stays 2. | [OFW-4.93 lv1 a:0x23DFDC-0x23E00C] |
| The teardown then stops the device's register block. | [OFW-4.93 lv1 a:0x23E010-0x23E014] |
| When the object's flag byte at +0 is set, the teardown disconnects the event receive port of the device's interrupt. | [OFW-4.93 lv1 a:0x23E018-0x23E020] [OFW-4.93 lv1 a:0x23E128-0x23E138] |
| The connection is the object of `connect_interrupt_event_receive_port`. | [OFW-4.93 lv1 a:0x353CE8-0x353CEC] [OFW-4.93 lv1 a:0x353838-0x35383C] |
| The disconnect function drops the connection's port. | [OFW-4.93 lv1 a:0x245780-0x245848] |
| The teardown destroys the 288-byte object at +24. | [OFW-4.93 lv1 a:0x23E024-0x23E044] |
| The teardown stores 0 in the interrupt mask at +32, -1 in the status indicator at +48 and 0 at +24. | [OFW-4.93 lv1 a:0x23E048-0x23E060] |
| When +56 holds the memory region of the status indicator, the teardown decrements the region's count at +192 and clears +56. | [OFW-4.93 lv1 a:0x23E064-0x23E0F4] |
| The teardown stores 3 in the state word and returns 0. | [OFW-4.93 lv1 a:0x23E0F8-0x23E108] |
| The open network device has 1 in its flag byte. | `NET_CONTROL_CAPTURE` |
| No input of `close_device` selects the failure of the stop function. | [OFW-4.93 lv1 a:0x243924-0x243968] |

## The close entry of bus 1 device 0

| Fact | Citation |
| --- | --- |
| The close entry of device 0 starts at 0x2294D4 and holds the device's lock at +104. | [OFW-4.93 lv1 a:0x2294D4] [OFW-4.93 lv1 a:0x35C898-0x35C89C] [OFW-4.93 lv1 a:0x32D6A8-0x32D6AC] |
| A clear open flag at +108, or a partition at +112 other than the caller's, gives -11. | [OFW-4.93 lv1 a:0x22952C-0x229588] |
| The close entry then removes the caller's DMA mappings with the function at 0x226A58. | [OFW-4.93 lv1 a:0x226A58] [OFW-4.93 lv1 a:0x22958C-0x229598] |
| The close entry then frees each DMA region that the caller holds. | [OFW-4.93 lv1 a:0x229594-0x229650] |
| The close entry then removes the caller's MMIO mappings with the function at 0x2292EC. | [OFW-4.93 lv1 a:0x2292EC] [OFW-4.93 lv1 a:0x229680-0x229688] |
| The close entry stores -1 at +112, clears the open flag and returns 0. | [OFW-4.93 lv1 a:0x22968C-0x2296A0] |
| The MMIO step calls the free of `unmap_device_mmio_region`, which calls the methods of the region's users before the release. | [OFW-4.93 lv1 a:0x229428] |

## The DMA unmap step of the close entry

| Fact | Citation |
| --- | --- |
| The unmap step walks each region of the list at +96, lv1's own region too. | [OFW-4.93 lv1 a:0x226AAC-0x226AC0] [OFW-4.93 lv1 a:0x226B34-0x226B3C] |
| The unmap step acts on each mapping whose word at +88 is 0 and whose partition at +8 is the caller's. | [OFW-4.93 lv1 a:0x226AE0-0x226AF8] |
| For a partition other than 0, the unmap step calls the device's entry at +184 with the bus address of the mapping. | [OFW-4.93 lv1 a:0x226B78-0x226BA4] [OFW-4.93 lv1 a:0x35C930-0x35C934] [OFW-4.93 lv1 a:0x32D468-0x32D46C] |
| The entry at +184 gets the I/O address of the bus address from the entry at +120, and returns that entry's failure at once. | [OFW-4.93 lv1 a:0x2279F8-0x227A28] |
| The entry at +184 clears the IOPTEs with the entry at +136. | [OFW-4.93 lv1 a:0x227A2C-0x227AA8] |
| On each path after the IOPTE step, the entry at +184 unlinks the mapping from the region and destroys it, whether that step failed or not. | [OFW-4.93 lv1 a:0x227AAC-0x227AC0] [OFW-4.93 lv1 a:0x227AEC-0x227B30] [OFW-4.93 lv1 a:0x22584C-0x2258B4] |
| Each mapping that `map_device_dma_region` makes has 0 at +88. | `DMA_MAP_CAPTURE` |

## The DMA free step of the close entry

| Fact | Citation |
| --- | --- |
| The free step calls the device's free method at 0x227650 for each region whose partition at +8 is the caller's. | [OFW-4.93 lv1 a:0x227650] [OFW-4.93 lv1 a:0x35C938-0x35C93C] [OFW-4.93 lv1 a:0x32D408-0x32D40C] [OFW-4.93 lv1 a:0x2295E8-0x22960C] |
| The free method gives -9 for a region that still holds a mapping, and the region stays. | [OFW-4.93 lv1 a:0x2276B8-0x2276C4] |
| The close entry skips a region that gets -9. | [OFW-4.93 lv1 a:0x229610-0x229614] [OFW-4.93 lv1 a:0x2296A4-0x2296AC] |
| For a region with no mapping, the free method releases the region's bus address, unlinks the region from the list at +96 and destroys it. | [OFW-4.93 lv1 a:0x2276C8-0x227768] |

## The bus address release of the close entry

| Fact | Citation |
| --- | --- |
| The release calls the device's method at +112 with the address at +48 of the region. | [OFW-4.93 lv1 a:0x2276C8-0x2276E4] |
| That method passes the backend at +136 and the pool index at +128 to the pool's release. | [OFW-4.93 lv1 a:0x22D918-0x22D924] [OFW-4.93 lv1 a:0x22CEE0-0x22CEE4] |
| The pool's release takes the backend object that the word at +160 of the pool selects, and passes the address to that object's free function. | [OFW-4.93 lv1 a:0x22CA78-0x22CB08] |
| The allocate's search takes the backend object that the same word selects. | [OFW-4.93 lv1 a:0x22CF80-0x22CFF0] |
| The free function holds a lock word that every pool shares. | [OFW-4.93 lv1 a:0x22AA4C-0x22AA60] |
| The free function finds the block of the object that holds the address, and the block's entry for the address. | [OFW-4.93 lv1 a:0x22AA6C-0x22AB24] |
| The free function unlinks that entry and destroys it. | [OFW-4.93 lv1 a:0x22AB28-0x22AB70] [OFW-4.93 lv1 a:0x22AB8C-0x22ABB8] |
| When the block holds another entry, the free function returns 0. | [OFW-4.93 lv1 a:0x22AB74-0x22AB88] |
| When the block holds no other entry, the free function unlinks the block and destroys it. | [OFW-4.93 lv1 a:0x22ABBC-0x22AC14] [OFW-4.93 lv1 a:0x22AC68-0x22AC98] |
| The free function then returns the block's range through the method at +32 of the object. | [OFW-4.93 lv1 a:0x22AC18-0x22AC3C] |
| The method at +32 reads no field of the object, and calls a function for each I/O segment of the range. | [OFW-4.93 lv1 a:0x22A5B4-0x22A62C] [OFW-4.93 lv1 a:0x22A630-0x22A6A8] |
| That function works on lv1's global segment table. | [OFW-4.93 lv1 a:0x2D890C-0x2D8990] |

## The segment give-back of the close entry

| Fact | Citation |
| --- | --- |
| The allocate's search takes the first gap that fits in a block of the object. | [OFW-4.93 lv1 a:0x22AD1C-0x22AE34] |
| The search starts the scan of each block at the end of the block's first entry. | [OFW-4.93 lv1 a:0x22AD1C-0x22AE34] |
| When no block has a gap that fits, the search makes a block from a new range. | [OFW-4.93 lv1 a:0x22B0B8-0x22B154] |
| The new range is the first free segment of the object's own range in the global segment table. | [OFW-4.93 lv1 a:0x2DA434-0x2DA470] [OFW-4.93 lv1 a:0x2D9D20-0x2D9D4C] [OFW-4.93 lv1 a:0x2D9E1C-0x2D9E38] [OFW-4.93 lv1 a:0x2D9694-0x2D96A8] |
| The pick of a new range tries each segment of the object's range in ascending order, and takes the first that it can claim. | [OFW-4.93 lv1 a:0x2D9634-0x2D96A8] |
| The free gives back a segment only when a call on the segment's object returns 0. | [OFW-4.93 lv1 a:0x2D8AA8-0x2D8AB4] |
| That call returns 7 when the object's byte at +432 is set. | [OFW-4.93 lv1 a:0x2D5DE4-0x2D5DF0] |
| When the byte is clear, that call sets the byte, drops the object's mappings and returns 0. | [OFW-4.93 lv1 a:0x2D5DF4-0x2D5E18] [OFW-4.93 lv1 a:0x2D5F20-0x2D5F40] |
| The allocate clears the byte when it makes the object. | [OFW-4.93 lv1 a:0x2D9944] |
| For a segment that has an owner, the free gives back the segment only when a lookup of that owner succeeds. | [OFW-4.93 lv1 a:0x2D8A50] [OFW-4.93 lv1 a:0x2D8C18-0x2D8C44] |
| A miss of the owner lookup returns 0 and does not give back the segment. | [OFW-4.93 lv1 a:0x2D8F60-0x2D8F64] |
| The free passes 0 in r5, and skips a compare of the owner. | [OFW-4.93 lv1 a:0x2D8A54-0x2D8A60] |

## The segment owner

| Fact | Citation |
| --- | --- |
| The owner is the object that the block's word at +8 selects from a global table. | [OFW-4.93 lv1 a:0x22A708] [OFW-4.93 lv1 a:0x22A748-0x22A788] [OFW-4.93 lv1 a:0x2DA2D4-0x2DA414] |
| The allocate stores the owner at +56 of the segment's object. | [OFW-4.93 lv1 a:0x2DA470] [OFW-4.93 lv1 a:0x2D9D68] [OFW-4.93 lv1 a:0x2D9ED8] [OFW-4.93 lv1 a:0x2D98D0] |
| The allocate finds or makes a record for the owner. | [OFW-4.93 lv1 a:0x2D9F14-0x2D9F20] |
| The record is in a hash at +104 of the table entry, with the owner's word at +80 as its key. | [OFW-4.93 lv1 a:0x2D7818-0x2D782C] [OFW-4.93 lv1 a:0x2D7854-0x2D78A4] |
| The free's owner lookup reads the same hash with the same key. | [OFW-4.93 lv1 a:0x2D8C20-0x2D8C30] [OFW-4.93 lv1 a:0x2D4288-0x2D4368] [OFW-4.93 lv1 a:0x2D4410-0x2D441C] |
| When lv1 makes the record, it adds a listener to the owner's list at +128. | [OFW-4.93 lv1 a:0x2D5BDC-0x2D5C20] |
| The listener removes the record from the hash only for event 3. | [OFW-4.93 lv1 a:0x2D3E40-0x2D3E88] [OFW-4.93 lv1 a:0x2D7658-0x2D7680] [OFW-4.93 lv1 a:0x2D76A4-0x2D772C] |
| The teardown of the record makes the call of the free on the segment's object, on the head of the record's segment list. | [OFW-4.93 lv1 a:0x2D714C-0x2D7178] |
| The teardown of the record then unlinks that segment, and makes the call again on each new head until the list is empty. | [OFW-4.93 lv1 a:0x2D72D4-0x2D7308] |
| The allocate links each segment's object into the record's segment list. | [OFW-4.93 lv1 a:0x2D9F7C-0x2D9F98] |
| The owner's id is the word at +80 of the caller's current object, and the search keys its blocks by it. | [OFW-4.93 lv1 a:0x22CF5C-0x22CF7C] [OFW-4.93 lv1 a:0x22D1B8-0x22D208] |

## The owner's event 3

| Fact | Citation |
| --- | --- |
| The listener node keeps the listener object at +56 and the next node at +48. | [OFW-4.93 lv1 a:0x2D5BDC-0x2D5C20] |
| The method at +16 of the listener object calls the listener with the event in r5. | [OFW-4.93 lv1 a:0x2D3E40-0x2D3E88] |
| One function calls the listeners of an owner's list at +128 with event 3. It sends event 2 and then event 3, each to that list and to a global list. | [OFW-4.93 lv1 a:0x2CBF6C-0x2CC0FC] |
| The one caller of that function is the owner's stop function. | [OFW-4.93 lv1 a:0x2CC554-0x2CC5C4] |
| The stop function calls it unless the owner's state word at +144 is 0, 1 or 4. For a state word of 2, it stores 3 first. | [OFW-4.93 lv1 a:0x2CC554-0x2CC5C4] [OFW-4.93 lv1 a:0x2CC580-0x2CC590] [OFW-4.93 lv1 a:0x2CC620-0x2CC62C] |
| The one caller of the stop function is a destroy function. | [OFW-4.93 lv1 a:0x3049C8] |
| The destroy function finds the owner by its id in the table that the owner lookup of the allocate reads. | [OFW-4.93 lv1 a:0x304814-0x304844] [OFW-4.93 lv1 a:0x2DA2D4-0x2DA2E8] [OFW-4.93 lv1 a:0x357F50-0x357F54] [OFW-4.93 lv1 a:0x358FE8-0x358FEC] |
| The two callers of the destroy function are handlers of lv1's request dispatcher. | [OFW-4.93 lv1 a:0x29922C] [OFW-4.93 lv1 a:0x29929C] [OFW-4.93 lv1 a:0x35F740-0x35F74C] [OFW-4.93 lv1 a:0x299F18-0x299F70] |
| No word of the image holds the address of the descriptor of these functions. | a search of the image for the descriptor addresses of the event function, the stop function and the destroy function |

## The close of bus 1 devices 1 and 2

| Fact | Citation |
| --- | --- |
| The close function calls the close of the controller in slot 0 for device 1 and in slot 1 for device 2. It returns that close's r3 zero-extended. | [OFW-4.93 lv1 a:0x23757C-0x23758C] [OFW-4.93 lv1 a:0x237508-0x237518] |
| The controller's close holds the controller's lock. | [OFW-4.93 lv1 a:0x23D854-0x23D87C] |
| When the state word at +240 is not 0 and the device's partition is the caller's, the controller's close clears each flagged slot of the 6 slots at +104. It then writes 0 to the register at +0xF00 of the controller's register block. | [OFW-4.93 lv1 a:0x23D880-0x23D898] [OFW-4.93 lv1 a:0x23D904-0x23D980] |
| When the state word is not 0, the controller's close stores 3 in it. | [OFW-4.93 lv1 a:0x23D89C-0x23D8A0] [OFW-4.93 lv1 a:0x23D8FC-0x23D900] |
| The controller's close calls the device's close entry and returns its r3 sign-extended. | [OFW-4.93 lv1 a:0x23D8A4-0x23D8D4] |
| After a close, the controller's next open writes the controller's registers before it sets the state word to 2. Those registers are in the controller's register block, outside partition memory. | [OFW-4.93 lv1 a:0x23DD2C-0x23DD94] |

## The close of the storage bus

| Fact | Citation |
| --- | --- |
| For device -1 of bus 4, the close entry is the close method of the storage bus object. | [OFW-4.93 lv1 a:0x259BD8] [OFW-4.93 lv1 a:0x35DD50-0x35DD54] [OFW-4.93 lv1 a:0x335640-0x335644] |
| The gate of the close method calls the object's method at +48, and then its methods at +232 and +240, which read the state of the storage devices. | [OFW-4.93 lv1 a:0x253FA0-0x254050] |
| The close method then calls a method of the partition's record through the record's own table. | [OFW-4.93 lv1 a:0x259CC0-0x259CD4] |

## The 4.93 kernel's calls of `close_device`

| Fact | Citation |
| --- | --- |
| The kernel sends hypercall 171 with the bus id and the device id at +16 and +8 of a device record. | [OFW-4.93 lv2_kernel a:0x80000000000A3570-0x80000000000A357C] |
| The kernel sends hypercall 171 with the bus id and the device id at +144 and +152 of a device record. | [OFW-4.93 lv2_kernel a:0x80000000000A90F8-0x80000000000A9104] [OFW-4.93 lv2_kernel a:0x80000000000AC2C4-0x80000000000AC2D0] |
| The kernel sends hypercall 171 for the storage bus with r4 = -1. | [OFW-4.93 lv2_kernel a:0x80000000000AD594-0x80000000000AD5B4] [OFW-4.93 lv2_kernel a:0x80000000000AE2F0-0x80000000000AE2FC] |

## The 4.93 kernel's boot calls of map_device_mmio_region

| Fact | Citation |
| --- | --- |
| The kernel's wrapper keeps the bus id, the device id and the size from r3, r4 and r6. | [OFW-4.93 lv2_kernel a:0x800000000007D860-0x800000000007D868] |
| For a flags word in r7 that sets none of the bits that it tests, the wrapper sends the call with its own r3 to r6 and r7 = 12. | [OFW-4.93 lv2_kernel a:0x800000000007D894-0x800000000007D8CC] |
| When r3 is 0, the wrapper keeps r4 as the logical partition address. | [OFW-4.93 lv2_kernel a:0x800000000007D8D0-0x800000000007D8DC] |
| The kernel's boot sends the call for the regions in slots 1 and 2 of device 1 of bus 1, and then for the same slots of device 2. | `MMIO_MAP_CAPTURE` `MMIO_LISTS_CAPTURE` `MMIO_DEVICE_2_CAPTURE` |
| Each mapping of these calls has partition 2 at +8, the address at +48 and +80 and the length at +56. | `MMIO_MAP_CAPTURE` `MMIO_LISTS_CAPTURE` `MMIO_DEVICE_2_CAPTURE` |

## `allocate_device_dma_region`

| Fact | Citation |
| --- | --- |
| The 4.93 row of `DMA_REGION_HANDLERS` holds the handler's address. | [OFW-4.93 lv1 a:0x306A6C] |
| The handler keeps r3 to r7. | [OFW-4.93 lv1 a:0x306A80] [OFW-4.93 lv1 a:0x306AA0-0x306AAC] |
| The handler refuses a bus id above `OPEN_DEVICE_BUS_MAX` with `DMA_REGION_BUS_RANGE_R3`. | [OFW-4.93 lv1 a:0x306B0C-0x306B10] [OFW-4.93 lv1 a:0x306BE8-0x306BF8] |
| The handler refuses flags above `DMA_REGION_FLAGS_MAX` with `DMA_REGION_FLAGS_RANGE_R3`. | [OFW-4.93 lv1 a:0x306B14-0x306B18] [OFW-4.93 lv1 a:0x306BFC-0x306C0C] |
| The handler zeroes the return slot of r4, HSPRG0 - 0x6A38, and calls the allocate function at 0x236F88 with the caller's partition, r3 to r7 and the address of that slot. | [OFW-4.93 lv1 a:0x236F88] [OFW-4.93 lv1 a:0x306B1C-0x306B54] |
| The handler returns the r3 of the allocate function. | [OFW-4.93 lv1 a:0x306B58] [OFW-4.93 lv1 a:0x306BC0] |
| The vector's entry zeroes the return slots. | [OFW-4.93 lv1 a:0x0C08] |

## The DMA region allocate path

| Fact | Citation |
| --- | --- |
| The function writes the slot of r4 only on success. | [OFW-4.93 lv1 a:0x23707C-0x237088] |
| The function first runs the access check, which gives `DMA_REGION_NO_BUS_R3` for bus 0 and `DMA_REGION_NOT_OPEN_R3` for a partition that did not open the device. | [OFW-4.93 lv1 a:0x2363E0] [OFW-4.93 lv1 a:0x236FE0-0x236FE8] |
| The function then looks up the device. For bus 1 this lookup is the lookup of the access check. | [OFW-4.93 lv1 a:0x236FEC-0x237004] |
| On bus 1, devices 1 and 2 take a path of their own, and device 0 continues. | [OFW-4.93 lv1 a:0x237008-0x23700C] [OFW-4.93 lv1 a:0x237108-0x237118] |
| For device 0, flags other than 0 get `DMA_REGION_FLAGS_R3`. | [OFW-4.93 lv1 a:0x237010-0x237024] |
| For device 0, the function calls the device's allocate function at 0x2267FC with the device, the partition, r5, r6 and two outputs: the address and a register mark. | [OFW-4.93 lv1 a:0x2267FC] [OFW-4.93 lv1 a:0x237058-0x237070] |
| On a nonzero r3, the function zero-extends it and sets bit (mark + 31) for a mark other than 0. | [OFW-4.93 lv1 a:0x2370B8-0x2370E4] |
| On 0, the function stores the address in the slot of r4 and returns 0. | [OFW-4.93 lv1 a:0x23707C-0x237088] |

## The DMA region allocate function of a device

| Fact | Citation |
| --- | --- |
| The function holds the device's lock at +88. | [OFW-4.93 lv1 a:0x226820-0x226844] |
| A size of 0 gets `DMA_REGION_SIZE_R3`. | [OFW-4.93 lv1 a:0x226848-0x22684C] [OFW-4.93 lv1 a:0x226928-0x226930] |
| A page shift that is not in `DMA_REGION_PAGE_SHIFTS` gets `DMA_REGION_PAGE_SHIFT_R3`. | [OFW-4.93 lv1 a:0x226850-0x226878] [OFW-4.93 lv1 a:0x226964-0x22696C] |
| A size that is not a multiple of the page gets `DMA_REGION_SIZE_R3`. | [OFW-4.93 lv1 a:0x226880-0x22688C] |
| After these checks, the function clears the mark and calls the device's entry at +152 with the device, the size, the page shift and the partition. | [OFW-4.93 lv1 a:0x226890-0x2268B0] |
| A nonzero r3 of the entry at +152 is the answer. | [OFW-4.93 lv1 a:0x2268B4-0x2268D0] |
| Otherwise the function gives the caller +48 of the region that the entry made. | [OFW-4.93 lv1 a:0x2268EC-0x2268F4] |

## The DMA region entry of device 0

| Fact | Citation |
| --- | --- |
| The method table of device 0 holds the entry at +152. | [OFW-4.93 lv1 a:0x35C910-0x35C914] [OFW-4.93 lv1 a:0x32D300-0x32D304] |
| The entry calls the device's entry at +88, which picks the bus address. | [OFW-4.93 lv1 a:0x226BF0-0x226C1C] |
| A nonzero r3 of the entry at +88 is the answer, sign-extended. | [OFW-4.93 lv1 a:0x226C20-0x226C58] |
| The entry allocates an 80-byte region. | [OFW-4.93 lv1 a:0x226C5C-0x226C70] |
| The entry fills the region with the partition at +8, the address at +16 and +48, the size at +56 and the page shift at +64. | [OFW-4.93 lv1 a:0x225CAC-0x225CDC] |
| The entry links the region into the device's list at +96 and returns 0. | [OFW-4.93 lv1 a:0x226C8C-0x226D0C] |
| When the allocation of the region fails, the entry returns `LV1_RESOURCE_SHORTAGE`. | [OFW-4.93 lv1 a:0x226D88-0x226D94] |

## The DMA region pool

| Fact | Citation |
| --- | --- |
| The method table of device 0 holds the entry at +88. | [OFW-4.93 lv1 a:0x35C8D0-0x35C8D4] [OFW-4.93 lv1 a:0x32E0E0-0x32E0E4] |
| When +120 of the device holds -1, the entry at +88 returns -17. | [OFW-4.93 lv1 a:0x22D990-0x22D9B0] |
| lv1's init fills +120 of the device. | [OFW-4.93 lv1 a:0x22DDF8-0x22DE08] |
| The +120 of device 0 holds 2. | `DMA_REGION_CAPTURE` |
| The entry at +88 calls the pool function at 0x22D3A4 with the device's backend at +136 and its index at +128. | [OFW-4.93 lv1 a:0x22D3A4] [OFW-4.93 lv1 a:0x22D9B4-0x22D9BC] |
| lv1's init sets the backend of device 0 to the system bus object and its index to 0. | [OFW-4.93 lv1 a:0x3A9924-0x3A9938] [OFW-4.93 lv1 a:0x3A9768-0x3A9780] [OFW-4.93 lv1 a:0x22DDD8-0x22DDDC] |
| The pool function rounds the size up to a power of two, as `dma_region_rounded_size` gives. | [OFW-4.93 lv1 a:0x22D404-0x22D41C] [OFW-4.93 lv1 a:0x22D4B8-0x22D4BC] [OFW-4.93 lv1 a:0x22D56C-0x22D570] |
| A rounded size above `DMA_REGION_SIZE_MAX` gets -17. | [OFW-4.93 lv1 a:0x22D3FC-0x22D42C] [OFW-4.93 lv1 a:0x22D4B8-0x22D4D0] [OFW-4.93 lv1 a:0x22D56C-0x22D580] |
| The allocate function of `allocate_device_dma_region` zero-extends that -17 with no mark, which gives `DMA_REGION_TOO_LARGE_R3`. | [OFW-4.93 lv1 a:0x2370B8-0x2370C4] |
| The pool function searches the pool for a free range of the rounded size. | [OFW-4.93 lv1 a:0x22D434-0x22D440] [OFW-4.93 lv1 a:0x22CEF8] |
| The search walks lists that lv1's own allocations change, under a global lock. | [OFW-4.93 lv1 a:0x22AC9C-0x22AD44] |
| For an index up to 15, the pool function subtracts the sum of the pool's words at +168 and +176 from the found address and adds 0x80000000. | [OFW-4.93 lv1 a:0x22D450-0x22D458] [OFW-4.93 lv1 a:0x22D584-0x22D598] [OFW-4.93 lv1 a:0x22D6B8-0x22D6F0] |

## The DMA region slots of devices 1 and 2

| Fact | Citation |
| --- | --- |
| The allocate function of `allocate_device_dma_region` sends the devices of `DMA_SLOT_DEVICES` to a path of their own, which has no flags check. | [OFW-4.93 lv1 a:0x237008-0x23700C] [OFW-4.93 lv1 a:0x237108-0x23711C] |
| The path takes the device's slot object, the controller object that `open_device` uses, from a table: entry 0 for device 1 and entry 1 for device 2. | [OFW-4.93 lv1 a:0x23710C-0x237120] [OFW-4.93 lv1 a:0x23D0F8-0x23D104] |
| The TOC slot at r2 - 25520 holds the table's address, 0x3682F8. | [OFW-4.93 lv1 a:0x353C88-0x353C8C] |
| The path calls the slot function at 0x23D4C4 with the slot object, the partition, r5, r6, r7 and two outputs. | [OFW-4.93 lv1 a:0x23D4C4] [OFW-4.93 lv1 a:0x237124-0x23713C] |
| On 0, the path stores the address as the path of device 0 does. | [OFW-4.93 lv1 a:0x237140-0x237144] |
| On a nonzero r3, the path does the mark handling of device 0's path. | [OFW-4.93 lv1 a:0x237148-0x237164] |
| The slot function holds the lock at +0 of the slot object. | [OFW-4.93 lv1 a:0x23D508-0x23D520] |
| The slot function calls the device's allocate function at 0x2267FC for the device at +24 of the slot object. | [OFW-4.93 lv1 a:0x2267FC] [OFW-4.93 lv1 a:0x23D524-0x23D540] |
| A nonzero r3 of that call is the answer, and no slot changes. | [OFW-4.93 lv1 a:0x23D544-0x23D548] |
| After a region is given, the slot function searches the six slots at +104, in order, for a free slot. | [OFW-4.93 lv1 a:0x23D54C-0x23D578] |
| When no slot is free, the slot function frees the region and returns `LV1_RESOURCE_SHORTAGE`. | [OFW-4.93 lv1 a:0x23D57C-0x23D590] |
| The slot function marks the free slot and stores the partition and the low word of the address in it. | [OFW-4.93 lv1 a:0x23D5D0-0x23D5FC] |
| The slot function calls a function that writes the flags, the size and the low word of the address to the slot object's register block. | [OFW-4.93 lv1 a:0x23D600] [OFW-4.93 lv1 a:0x23D3A8-0x23D4C0] |
| That function returns 0, and the slot function then returns 0. | [OFW-4.93 lv1 a:0x23D604-0x23D608] |

## The devices of the DMA region slots

| Fact | Citation |
| --- | --- |
| The lookup gives device 1 the code 3. | [OFW-4.93 lv1 a:0x235DA4-0x235DAC] |
| The code 3 selects +56 of the system bus object. | [OFW-4.93 lv1 a:0x22B838-0x22B844] |
| The device at +24 of device 1's slot object is the device that the access check finds. | `DMA_SLOTS_CAPTURE` |
| The method table of device 1 is the method table of device 0. | `DMA_SLOTS_CAPTURE` |
| The +120 of device 1 holds 5. | `DMA_SLOTS_CAPTURE` |
| The pool index at +128 of device 1 is 3. | `DMA_SLOTS_CAPTURE` |
| The device at +24 of device 2's slot object is the device at +64 of the system bus object. | `MMIO_DEVICE_2_CAPTURE` |
| lv1's init stores device 2 at +64 of the system bus object. | [OFW-4.93 lv1 a:0x3A9AC4] |
| The method table of device 2 is the method table of device 0, and its +120 holds 6. | `MMIO_DEVICE_2_CAPTURE` |
| The pool index at +128 of device 2 is 4, and its backend at +136 is the system bus object. | `MMIO_DEVICE_2_CAPTURE` |

## The DMA region pool of each device

| Fact | Citation |
| --- | --- |
| The pool function takes the pool at +32 + 8 x index of the backend. | [OFW-4.93 lv1 a:0x22D3B0-0x22D3F0] |
| The search and the address step take the same pool. | [OFW-4.93 lv1 a:0x22CF80-0x22CF88] [OFW-4.93 lv1 a:0x22D584-0x22D590] |
| Index 3 selects +56 of the system bus object, which holds device 1. | [OFW-4.93 lv1 a:0x22B838-0x22B844] |
| Index 4 selects +64 of the system bus object, which holds device 2. | [OFW-4.93 lv1 a:0x3A9AC4] |
| The search and the free take their address allocator from a table of the backend at the index k, the word at +160 of the pool. | [OFW-4.93 lv1 a:0x22CA78-0x22CA84] [OFW-4.93 lv1 a:0x22CF80-0x22CF8C] |
| The pool's constructor stores at +160 the word that its caller gives. | [OFW-4.93 lv1 a:0x3A9750-0x3A9780] [OFW-4.93 lv1 a:0x22DDE4] |
| lv1's init gives index 0 the word 2. | [OFW-4.93 lv1 a:0x3A9924-0x3A9938] |
| lv1's init gives index 3 the word 8. | [OFW-4.93 lv1 a:0x3A9A4C-0x3A9A5C] |
| lv1's init gives index 4 the word 9. | [OFW-4.93 lv1 a:0x3A9AA0-0x3A9AB0] |
| When the object that r13 - 26600 locates and its +80 are not 0, the search and the free take the allocator at +328 + 8 x k. | [OFW-4.93 lv1 a:0x22CA1C-0x22CA74] [OFW-4.93 lv1 a:0x22CC9C-0x22CCBC] [OFW-4.93 lv1 a:0x22CF5C-0x22CF7C] [OFW-4.93 lv1 a:0x22D1E4-0x22D208] |
| Otherwise the search and the free take the allocator at +192 + 8 x k. | [OFW-4.93 lv1 a:0x22CAA4-0x22CAC4] [OFW-4.93 lv1 a:0x22CFAC-0x22CFCC] |
| Each of devices 0, 1 and 2 has an allocator at +328 + 8 x k, and devices 1 and 2 have none at +192 + 8 x k. | `DMA_SEGMENTS_CAPTURE` |
| The backend's init clears each allocator entry. | [OFW-4.93 lv1 a:0x22B738-0x22B754] |
| The first use of a clear entry at +328 stores a new 56-byte allocator in it. | [OFW-4.93 lv1 a:0x22CD58-0x22CD90] |
| The allocator's constructor stores two ranges, the first at +8 and +16 and the second at +32 and +40. | [OFW-4.93 lv1 a:0x22A1F0-0x22A214] |
| The ranges come from k. | [OFW-4.93 lv1 a:0x22CCCC-0x22CCF8] [OFW-4.93 lv1 a:0x22CD38-0x22CD54] |
| For k = 2, the ranges start at 0x1_4000_0000 and 0x1_2000_0000. | [OFW-4.93 lv1 a:0x22CD9C-0x22CDAC] |
| For k = 8, the ranges start at 0x4_4000_0000 and 0x4_2000_0000. | [OFW-4.93 lv1 a:0x22CDE4-0x22CDF8] |
| For k = 9, the ranges start at 0x5_4000_0000 and 0x5_2000_0000. | [OFW-4.93 lv1 a:0x22CDFC-0x22CE10] |
| The first range has the size 0x4000_0000, and the second range has the size 0x2000_0000. | [OFW-4.93 lv1 a:0x22CCCC-0x22CCF8] [OFW-4.93 lv1 a:0x22CD38-0x22CD54] |

## The I/O segments of the DMA region allocators

| Fact | Citation |
| --- | --- |
| The ranges that the allocators give are 256 MB I/O segments of one global table. | [OFW-4.93 lv1 a:0x2D9D20-0x2D9D4C] [OFW-4.93 lv1 a:0x2D9E1C-0x2D9E2C] |
| The table's entry count is the word that the TOC slot r2 - 8480 locates, and the table is the doubleword that the TOC slot r2 - 8488 locates. | [OFW-4.93 lv1 a:0x2D9D20-0x2D9D4C] [OFW-4.93 lv1 a:0x2D9E1C-0x2D9E2C] |
| The table's entry count is 1. | `DMA_SEGMENTS_CAPTURE` |
| When the search finds no gap, it asks the allocator's method at +24 for a new range, and passes the word that it then stores at +8 of the new block. | [OFW-4.93 lv1 a:0x22B0B8-0x22B0E8] [OFW-4.93 lv1 a:0x22B13C] |
| The method at +24 takes the second range for the word 1 and the first range for another word, and passes the range to the function at 0x2DA2C8. | [OFW-4.93 lv1 a:0x22A748-0x22A7AC] [OFW-4.93 lv1 a:0x22A824-0x22A834] |
| The function at 0x2DA2C8 computes the range's first segment, `base >> 28`, and its end, `(base + size) >> 28`. | [OFW-4.93 lv1 a:0x2DA434-0x2DA460] |
| The function at 0x2DA2C8 calls the function at 0x2D9D20 with entry 0 of the table and both bounds. | [OFW-4.93 lv1 a:0x2DA454-0x2DA470] |
| The function at 0x2D9D20 passes the bounds to the function at 0x2D9868. | [OFW-4.93 lv1 a:0x2D9EB8-0x2D9EE0] |
| The function at 0x2D9868 gets the segment from the function at 0x2D9510. | [OFW-4.93 lv1 a:0x2D9960-0x2D9974] |
| The function at 0x2D9510 caps the end at 0x80. | [OFW-4.93 lv1 a:0x2D9680-0x2D9690] [OFW-4.93 lv1 a:0x2D9858] |
| The function at 0x2D9510 then claims the first free segment `s` with `first <= s < end` in the table's segment bitmap. | [OFW-4.93 lv1 a:0x2D9694-0x2D96A8] [OFW-4.93 lv1 a:0x2D9634-0x2D964C] |
| The claim changes the bit of `s` alone. | [OFW-4.93 lv1 a:0x2CA160-0x2CA198] |
| With no free segment in the range, the call fails. | [OFW-4.93 lv1 a:0x2D997C-0x2D9980] [OFW-4.93 lv1 a:0x2D9F04-0x2D9F08] |
| The bus address of the new range is `s << 28`. | [OFW-4.93 lv1 a:0x2DA0F8-0x2DA104] |
| When a free empties a block, the allocator's method at +32 passes each segment of the block to the function at 0x2D890C. | [OFW-4.93 lv1 a:0x22A660-0x22A684] |
| The function at 0x2D890C works on the segment `s = address >> 28` alone. | [OFW-4.93 lv1 a:0x2D8974-0x2D8990] |
| The function at 0x2D890C gives back `s` by setting the bit of `s`. | [OFW-4.93 lv1 a:0x2D8C84-0x2D8CAC] [OFW-4.93 lv1 a:0x2D8D64-0x2D8D6C] [OFW-4.93 lv1 a:0x2CA544-0x2CA570] |
| The blocks of each device are in the device's own first range, and the bitmap holds their segments. | `DMA_SEGMENTS_CAPTURE` |

## The order of the DMA regions

| Fact | Citation |
| --- | --- |
| The pool search walks lists that lv1's own allocations change. | [OFW-4.93 lv1 a:0x22D434-0x22D440] [OFW-4.93 lv1 a:0x22CEF8] |
| The list of device 1 holds its five regions with region 1 at the head, and each region links to the region before it. | `DMA_SLOTS_CAPTURE` |
| The link step calls the method of the region class 0x35C560 for each region, and that method returns 0. | [OFW-4.93 lv1 a:0x35C570-0x35C574] [OFW-4.93 lv1 a:0x32CFA0-0x32CFA4] [OFW-4.93 lv1 a:0x2258F8-0x2258FC] |
| When that method returns 0 for each region, the link step adds the new region at the tail. | [OFW-4.93 lv1 a:0x226CA4-0x226CDC] [OFW-4.93 lv1 a:0x226D6C-0x226D78] |
| Slots 0 to 4 of device 1 hold the regions in the order of the list, and slot 5 is free. | `DMA_SLOTS_CAPTURE` |

## The 4.93 kernel's DMA region allocate call

| Fact | Citation |
| --- | --- |
| The kernel's wrapper sends its caller's bus id, device id and size in r3, r4 and r5. | [OFW-4.93 lv2_kernel a:0x8000000000095848-0x800000000009585C] |
| The wrapper sends in r6 the base-2 logarithm of the page size: 12, 16, 20 or 24. | [OFW-4.93 lv2_kernel a:0x8000000000095794-0x80000000000957FC] |
| The wrapper sends its caller's flags in r7. | [OFW-4.93 lv2_kernel a:0x8000000000095830] [OFW-4.93 lv2_kernel a:0x8000000000095854] |
| The network device's caller takes the bus id and the device id from +144 and +152 of its device record, and sends flags 0. | [OFW-4.93 lv2_kernel a:0x80000000000AA488-0x80000000000AA4A0] |
| The call for device 1 has flags 1, and the README of the capture gives its inputs. | `DMA_SLOTS_CAPTURE` |
| When r3 is 0, the wrapper stores r4 as the region's address. | [OFW-4.93 lv2_kernel a:0x8000000000095860-0x8000000000095880] |

## `free_device_dma_region`

| Fact | Citation |
| --- | --- |
| The 4.93 row of `DMA_FREE_HANDLERS` holds the handler's address. | [OFW-4.93 lv1 a:0x306918] |
| The handler keeps r3 to r5. | [OFW-4.93 lv1 a:0x30692C] [OFW-4.93 lv1 a:0x306944-0x306948] |
| The handler refuses a bus id above `OPEN_DEVICE_BUS_MAX` with `DMA_FREE_BUS_RANGE_R3`. | [OFW-4.93 lv1 a:0x3069A8-0x3069AC] [OFW-4.93 lv1 a:0x306A58-0x306A68] |
| The handler calls the free function at 0x236E3C with the caller's partition and r3 to r5. | [OFW-4.93 lv1 a:0x236E3C] [OFW-4.93 lv1 a:0x3069B0-0x3069CC] |
| The handler returns the r3 of the free function and writes no other return slot. | [OFW-4.93 lv1 a:0x3069D0] [OFW-4.93 lv1 a:0x306A38] |
| The vector's entry zeroes the return slots. | [OFW-4.93 lv1 a:0x0C08] |

## The DMA region free path

| Fact | Citation |
| --- | --- |
| The function first runs the access check, which gives `DMA_FREE_NO_BUS_R3` for bus 0 and `DMA_FREE_NOT_OPEN_R3` for a partition that did not open the device. | [OFW-4.93 lv1 a:0x2363E0] [OFW-4.93 lv1 a:0x236E7C-0x236E84] |
| The function zero-extends a failed status and sets bit (mark + 31) for a mark other than 0. | [OFW-4.93 lv1 a:0x236EC8-0x236EE4] |
| For bus 1, the access check first calls the function at 0x235D40 with the device id. | [OFW-4.93 lv1 a:0x235D40] |
| A return of 0 from the function at 0x235D40 gets -6 with mark 2. | [OFW-4.93 lv1 a:0x2364A0-0x2364B4] [OFW-4.93 lv1 a:0x236464-0x236474] |
| The function then looks up the device. | [OFW-4.93 lv1 a:0x236E88-0x236E90] |
| A miss of the lookup gives -6, sign-extended, with no mark. | [OFW-4.93 lv1 a:0x236E94-0x236EA0] |
| For device 1 or 2 of bus 1, the function calls the slot free function at 0x23D644 with the device's slot object. | [OFW-4.93 lv1 a:0x23D644] [OFW-4.93 lv1 a:0x236EA4-0x236F34] |
| The slot object of device 1 is entry 0 of the table that `allocate_device_dma_region` reads, and the slot object of device 2 is entry 1. | [OFW-4.93 lv1 a:0x236F0C-0x236F24] [OFW-4.93 lv1 a:0x23D0F8-0x23D104] |
| For each other device, the function calls the device's free function at 0x22622C with the device, the partition, r5 and a mark. | [OFW-4.93 lv1 a:0x22622C] [OFW-4.93 lv1 a:0x236EAC-0x236EBC] |
| On 0, the function returns 0. | [OFW-4.93 lv1 a:0x236F60-0x236F84] |
| A nonzero r3 gets the zero-extension and the mark of an access check failure. | [OFW-4.93 lv1 a:0x236EC0-0x236EE4] [OFW-4.93 lv1 a:0x236F38-0x236F5C] |

## The DMA region free function of a device

| Fact | Citation |
| --- | --- |
| The function holds the device's lock at +88. | [OFW-4.93 lv1 a:0x226258-0x22627C] |
| The function finds the region that holds the bus address with the device's entry at +200, which walks the device's region list at +96 and checks no partition. | [OFW-4.93 lv1 a:0x226280-0x2262A0] [OFW-4.93 lv1 a:0x35C940-0x35C944] [OFW-4.93 lv1 a:0x32D450-0x32D454] |
| When no region holds the address, the answer is `DMA_FREE_NO_REGION_R3`. | [OFW-4.93 lv1 a:0x2263BC-0x2263C8] |
| A bus address other than the region's address at +48 gets `DMA_FREE_ADDRESS_R3`. | [OFW-4.93 lv1 a:0x2262AC-0x2262B4] [OFW-4.93 lv1 a:0x22635C-0x226364] |
| The function clears the mark and calls the device's entry at +192, the free method. | [OFW-4.93 lv1 a:0x2262B8-0x2262D8] [OFW-4.93 lv1 a:0x35C938-0x35C93C] [OFW-4.93 lv1 a:0x32D408-0x32D40C] |
| When the free method returns a nonzero r3, the function stores mark 3. | [OFW-4.93 lv1 a:0x22631C-0x226320] |
| The function returns the r3 of the free method, sign-extended. | [OFW-4.93 lv1 a:0x2262F8] [OFW-4.93 lv1 a:0x226338] |

## The DMA region free method

| Fact | Citation |
| --- | --- |
| The free method starts at 0x227650. | [OFW-4.93 lv1 a:0x227650] |
| A region that is not in the list at +96 gets -6. | [OFW-4.93 lv1 a:0x227660-0x227698] |
| A region that holds a mapping gets `LV1_BUSY`. | [OFW-4.93 lv1 a:0x2276B8-0x2276C4] |
| The doubleword at +72 of a region is the head of its mapping list. | [OFW-4.93 lv1 a:0x225860-0x225898] |
| Otherwise the method releases the region's bus address through the device's method at +112, unlinks the region from the list at +96, destroys the region and returns 0. | [OFW-4.93 lv1 a:0x2276C8-0x22773C] |
| The method does not read the r3 of the release. | [OFW-4.93 lv1 a:0x2276C8-0x22773C] |

## The DMA region slot free function

| Fact | Citation |
| --- | --- |
| The function holds the lock at +0 of the slot object. | [OFW-4.93 lv1 a:0x23D678-0x23D698] |
| The function clears the mark and calls the device's free function for the device at +24 of the slot object, with the partition and the bus address. | [OFW-4.93 lv1 a:0x23D69C-0x23D6B4] |
| A nonzero r3 of that call is the answer, sign-extended, with the mark that the device's free function stored. | [OFW-4.93 lv1 a:0x23D6B8-0x23D6C0] [OFW-4.93 lv1 a:0x23D798-0x23D7AC] |
| The function searches the six slots at +104, in order, for a marked slot that holds the partition and the low word of the bus address. | [OFW-4.93 lv1 a:0x23D6C4-0x23D70C] |
| The function calls the function that writes the slot's registers with 0 in r5 to r7. | [OFW-4.93 lv1 a:0x23D3A8] [OFW-4.93 lv1 a:0x23D710-0x23D724] |
| The function searches again, clears the mark of the slot that it finds, calls the register function again and returns 0. | [OFW-4.93 lv1 a:0x23D728-0x23D794] |
| When a search finds no slot, the function returns -1. | [OFW-4.93 lv1 a:0x23D7D4-0x23D7EC] |

## The 4.93 kernel's DMA region free calls

| Fact | Citation |
| --- | --- |
| The kernel's wrapper starts at 0x8000000000095758. | [OFW-4.93 lv2_kernel a:0x8000000000095758] |
| The wrapper sends r3 to r5 of its caller: the bus id, the device id and the bus address of the region. | [OFW-4.93 lv2_kernel a:0x8000000000095758-0x8000000000095764] |
| No direct call path from the kernel's entries reaches the wrapper. | a search of the image for a direct call path from the kernel's entries to the wrapper |

## `map_device_dma_region`

| Fact | Citation |
| --- | --- |
| The 4.93 row of `DMA_MAP_HANDLERS` holds the handler's address. | [OFW-4.93 lv1 a:0x306770] |
| The handler keeps r3 to r8. | [OFW-4.93 lv1 a:0x306784-0x3067B8] |
| The handler refuses a bus id above `OPEN_DEVICE_BUS_MAX` with `DMA_MAP_BUS_RANGE_R3`. | [OFW-4.93 lv1 a:0x306818-0x30681C] [OFW-4.93 lv1 a:0x306904-0x306914] |
| The handler then refuses flags that set a bit outside `DMA_MAP_FLAGS_MASK` with `DMA_MAP_FLAGS_R3`. | [OFW-4.93 lv1 a:0x306820-0x30683C] |
| The DMA map function starts at 0x236D1C. | [OFW-4.93 lv1 a:0x236D1C] |
| The handler then calls the DMA map function with the caller's partition and r3 to r8. | [OFW-4.93 lv1 a:0x3068D0-0x3068F8] |
| The handler returns the r3 of the DMA map function, and writes no return slot. | [OFW-4.93 lv1 a:0x3068FC] [OFW-4.93 lv1 a:0x3068A4] |
| The vector's entry zeroes the return slots. | [OFW-4.93 lv1 a:0x0C08] |

## The DMA map function

| Fact | Citation |
| --- | --- |
| The function first runs the access check, which `allocate_device_dma_region` also runs. The first failure of its steps is the answer. | [OFW-4.93 lv1 a:0x2363E0] [OFW-4.93 lv1 a:0x236D74] |
| In the access check, bus 0 gets `DMA_MAP_NO_BUS_R3`, and a partition that did not open the device gets `DMA_MAP_NOT_OPEN_R3`. | [OFW-4.93 lv1 a:0x236420-0x236428] [OFW-4.93 lv1 a:0x236534-0x236538] |
| The function zero-extends a failed status of the access check and sets bit (mark + 31) for a mark other than 0. | [OFW-4.93 lv1 a:0x236D88] [OFW-4.93 lv1 a:0x236E1C-0x236E38] |
| The function then looks up the device with the bus id and the device id. | [OFW-4.93 lv1 a:0x236D80-0x236D90] |
| The function takes no path of its own for devices 1 and 2 of bus 1. | [OFW-4.93 lv1 a:0x236D1C-0x236DB8] |
| The device's DMA map function starts at 0x227218. | [OFW-4.93 lv1 a:0x227218] |
| The function then calls the device's DMA map function with the device, the partition, the bus address, the logical partition address, the length, the flags and a mark. | [OFW-4.93 lv1 a:0x236D94-0x236DB8] |
| The function zero-extends a nonzero r3 of that call and sets bit (mark + 31) for a mark other than 0. | [OFW-4.93 lv1 a:0x236DBC-0x236DE4] |

## The device's DMA map function

| Fact | Citation |
| --- | --- |
| The function holds the device's lock at +88. | [OFW-4.93 lv1 a:0x227268-0x22728C] |
| The function first finds the region that holds the bus address with the device's entry at +200. | [OFW-4.93 lv1 a:0x227290-0x2272B8] [OFW-4.93 lv1 a:0x35C940-0x35C944] [OFW-4.93 lv1 a:0x32D450-0x32D454] |
| The entry at +200 walks the device's region list at +96 and checks no partition. | [OFW-4.93 lv1 a:0x22799C-0x2279D0] |
| When no region holds the bus address, the answer is `DMA_MAP_NO_REGION_R3`. | [OFW-4.93 lv1 a:0x227444-0x22744C] |
| A length of 0 or above the region's size then gets `DMA_MAP_LENGTH_R3`. | [OFW-4.93 lv1 a:0x2272BC-0x2272CC] [OFW-4.93 lv1 a:0x2273E8-0x2273F0] |
| The function then runs the range check that `dma_map_range_free` implements. A range that fails it gets `DMA_MAP_BUSY_R3`. | [OFW-4.93 lv1 a:0x2257C4-0x225848] [OFW-4.93 lv1 a:0x2272D0-0x2272E4] [OFW-4.93 lv1 a:0x2273F8-0x227400] |
| A page of the region holds 2^(page shift) bytes. | [OFW-4.93 lv1 a:0x2272E8-0x227328] |
| The function then runs the page checks that `dma_map_alignment_r3` implements. | [OFW-4.93 lv1 a:0x22732C-0x227358] |
| The function then clears the mark and calls the device's entry at +168. | [OFW-4.93 lv1 a:0x22735C-0x227398] [OFW-4.93 lv1 a:0x35C920-0x35C924] [OFW-4.93 lv1 a:0x32D480-0x32D484] |
| The function returns the r3 of that entry, sign-extended. | [OFW-4.93 lv1 a:0x2273B0] |

## Device 0's DMA map entry at +168

| Fact | Citation |
| --- | --- |
| Device 0's entry at +168 starts at 0x227B34. | [OFW-4.93 lv1 a:0x227B34] |
| The entry first calls the device's entry at +120, which gives the I/O address of the bus address. | [OFW-4.93 lv1 a:0x227BDC-0x227C10] [OFW-4.93 lv1 a:0x35C8F0-0x35C8F4] [OFW-4.93 lv1 a:0x32E008-0x32E00C] |
| The entry at +120 returns -17 when the 32-bit word at +160 of the device is `DMA_MAP_NO_IO_WORD`, or when the bus address is outside `DMA_MAP_IO_BUS_ADDRESSES`. | [OFW-4.93 lv1 a:0x22D718-0x22D760] |
| The 32-bit word at +160 of device 0 is 2. | `DMA_REGION_CAPTURE` |
| The entry then calls the device's entry at +136. | [OFW-4.93 lv1 a:0x227C50-0x227C98] [OFW-4.93 lv1 a:0x35C900-0x35C904] [OFW-4.93 lv1 a:0x32D360-0x32D364] |
| The entry at +136 writes the IOPTE of each page with an lv1 function, and returns -17 when one write fails. | [OFW-4.93 lv1 a:0x2D7E9C] [OFW-4.93 lv1 a:0x227124-0x2271E4] |
| The DMA mapping function starts at 0x225E18. | [OFW-4.93 lv1 a:0x225E18] |
| The entry then makes the mapping with the DMA mapping function. | [OFW-4.93 lv1 a:0x227C9C] |
| The DMA mapping function repeats the range check. | [OFW-4.93 lv1 a:0x225F7C-0x226048] |
| The DMA mapping function makes a 96-byte allocation, which can fail. | [OFW-4.93 lv1 a:0x225E60-0x225E74] |
| When the allocation fails, the entry undoes the IOPTE writes and returns `LV1_RESOURCE_SHORTAGE`. | [OFW-4.93 lv1 a:0x227D08-0x227D2C] |
| The entry then stores the logical partition address at +80 of the mapping and returns 0. | [OFW-4.93 lv1 a:0x227CC4-0x227CD0] |

## The DMA mapping function

| Fact | Citation |
| --- | --- |
| The function fills the mapping with the partition, the offset of the bus address in the region, the logical partition address and the length. It does not keep the flags. | [OFW-4.93 lv1 a:0x225E78-0x225EB4] |
| The function links the mapping into the region's list at +72. | [OFW-4.93 lv1 a:0x225EB8-0x225F50] |
| The function keeps each region's list sorted by the offset at +16, highest first. | [OFW-4.93 lv1 a:0x225EB8-0x225F10] [OFW-4.93 lv1 a:0x225FBC-0x225FE0] |
| The function writes that offset and the mapping's class. | [OFW-4.93 lv1 a:0x225E80-0x225EA4] |
| The entry at +16 of the mapping's class is the compare function. | [OFW-4.93 lv1 a:0x35C548-0x35C54C] [OFW-4.93 lv1 a:0x32D108-0x32D10C] [OFW-4.93 lv1 a:0x225C88-0x225CA8] |

## The DMA map of devices 1 and 2 of bus 1

| Fact | Citation |
| --- | --- |
| The device lookup sends bus 1 to the lookup of bus 1. | [OFW-4.93 lv1 a:0x236594-0x2365AC] [OFW-4.93 lv1 a:0x236648-0x236658] |
| The lookup of bus 1 takes slot 0, 3 or 4 of the system bus object for device 0, 1 or 2. | [OFW-4.93 lv1 a:0x235D88-0x235DE8] [OFW-4.93 lv1 a:0x22B838-0x22B844] |
| The lookup of bus 1 reaches the map path of each device in `DMA_MAP_DEVICES`. | [OFW-4.93 lv1 a:0x235D98-0x235DB8] |
| Device 3 takes a path of its own in the lookup of bus 1. | [OFW-4.93 lv1 a:0x235DBC-0x235DC0] |
| Any other device id takes slot 14 of the system bus object, the doubleword at +144. | [OFW-4.93 lv1 a:0x235DC4-0x235DE8] [OFW-4.93 lv1 a:0x22B838-0x22B844] |
| The DMA map function gives the device's DMA map function the device and no device id. | [OFW-4.93 lv1 a:0x236D94-0x236DB8] |
| Devices 1 and 2 have the method table of device 0. | `DMA_SLOTS_CAPTURE` `MMIO_DEVICE_2_CAPTURE` |
| The region lists of devices 1 and 2 hold only the regions of the game OS partition. | `DMA_SLOTS_CAPTURE` `MMIO_DEVICE_2_CAPTURE` |
| The 32-bit word at +160 is 8 for device 1 and 9 for device 2. | `DMA_MAPPINGS_CAPTURE` |
| For a bus address in `DMA_MAP_IO_BUS_ADDRESSES`, the entry at +120 gives the low 31 bits of the bus address plus the device's doublewords at +168 and +176. | [OFW-4.93 lv1 a:0x22D75C-0x22D778] |
| The doublewords at +168 and +176 are 0x400000000 and 0 for device 1, and 0x500000000 and 0 for device 2. | `DMA_MAPPINGS_CAPTURE` |
| The capture holds the mapping of each call that the kernel sends for devices 1 and 2. | `DMA_MAPPINGS_CAPTURE` |

## The IOPTE writes of a DMA map

| Fact | Citation |
| --- | --- |
| Device 0's entry at +136 calls the IOPTE write function once for each page. | [OFW-4.93 lv1 a:0x2D7E9C] [OFW-4.93 lv1 a:0x227174-0x2271AC] |
| The call gives the IOMMU number 0 and the mode 0. | [OFW-4.93 lv1 a:0x227188-0x22718C] |
| The call gives the I/O address and the logical partition address of the page, and the caller's flags. | [OFW-4.93 lv1 a:0x227174-0x2271AC] |
| The call gives the device's doubleword at +120 as the I/O id. | [OFW-4.93 lv1 a:0x227C58] |
| The write function first compares the IOMMU number with a word of lv1's IOMMU state that the TOC slot at r2 - 8480 points to. | [OFW-4.93 lv1 a:0x2D7E9C-0x2D7EE8] |
| The write function then compares the I/O address with 1 shifted left by the word at +16 of the IOMMU object. | [OFW-4.93 lv1 a:0x2D7EEC-0x2D7F0C] |
| The write function then refuses an I/O id above 0x7FF. | [OFW-4.93 lv1 a:0x2D7F10-0x2D7F14] |
| The write function then repeats the check of `DMA_MAP_FLAGS_MASK`. | [OFW-4.93 lv1 a:0x2D7F18-0x2D7F28] |
| Bits 28 and up of the I/O address select a segment. A function tests the segment, and the tables of the IOMMU object at +88, +96 and +100 give the segment's entry. | [OFW-4.93 lv1 a:0x2D80C0-0x2D818C] |
| The write function compares the entry's doubleword at +56 with the doubleword at r13 - 26600. | [OFW-4.93 lv1 a:0x2D7F68-0x2D7F74] [OFW-4.93 lv1 a:0x2D8190-0x2D8198] |
| The write function then calls the entry's write function. | [OFW-4.93 lv1 a:0x2D819C-0x2D81AC] |
| The entry's write function checks the logical partition address against the entry's page, and the offset in the segment against the entry's bound. | [OFW-4.93 lv1 a:0x2D62A0-0x2D62C4] |
| When flag bit 0 or 1 is set, the entry's write function gives the logical partition address to a lookup that no image read shows. | [OFW-4.93 lv1 a:0x2D62C8-0x2D62D4] [OFW-4.93 lv1 a:0x2D6564-0x2D656C] |
| A failed step gives a status other than 0, and the entry at +136 then returns -17. | [OFW-4.93 lv1 a:0x2D822C-0x2D82EC] |

## The 4.93 kernel's call of `map_device_dma_region`

| Fact | Citation |
| --- | --- |
| The kernel sends the call only from its map wrapper. | [OFW-4.93 lv2_kernel a:0x800000000007d4fc] |
| The map wrapper has two callers. | [OFW-4.93 lv2_kernel a:0x80000000000954a4-0x80000000000954d4] [OFW-4.93 lv2_kernel a:0x80000000000aa4b0-0x80000000000aa4cc] |
| Each caller gives the map wrapper 0 as the flags word in r9. | [OFW-4.93 lv2_kernel a:0x80000000000954d0-0x80000000000954d4] [OFW-4.93 lv2_kernel a:0x80000000000aa4c8-0x80000000000aa4cc] |
| No other branch of the image goes to the map wrapper, and no code loads its function descriptor. | a search of the image for branches to the wrapper and loads of its descriptor; [OFW-4.93 lv2_kernel a:0x800000000030fce8-0x800000000030fcfc] |
| From a flags word of 0, the map wrapper sets the IOPTE flags to `GAME_OS_DMA_MAP_FLAGS`. | [OFW-4.93 lv2_kernel a:0x800000000007d50c-0x800000000007d5bc] |
| For each page of its buffer, the map wrapper sends the call with the bus id and the device id in r3 and r4, the logical partition address of the page in r5, the bus address of the page in r6, the page size in r7 and the flags in r8. | [OFW-4.93 lv2_kernel a:0x800000000007d678-0x800000000007d6b4] |
| A status of -9 or -2 makes the map wrapper unmap the pages that it mapped. | [OFW-4.93 lv2_kernel a:0x800000000007d6c4-0x800000000007d73c] |
| The captures hold the record that lv1 keeps of the calls. | `DMA_MAP_CAPTURE` `DMA_MAPPINGS_CAPTURE` |

## `unmap_device_dma_region`

| Fact | Citation |
| --- | --- |
| The 4.93 row of `DMA_UNMAP_HANDLERS` holds the handler's address. | [OFW-4.93 lv1 a:0x30660C] |
| The handler keeps r3 to r6. | [OFW-4.93 lv1 a:0x306620] [OFW-4.93 lv1 a:0x30663C-0x306644] |
| The handler refuses a bus id above `OPEN_DEVICE_BUS_MAX` with `DMA_UNMAP_BUS_RANGE_R3`. | [OFW-4.93 lv1 a:0x3066A4-0x3066A8] [OFW-4.93 lv1 a:0x30675C-0x30676C] |
| The DMA unmap function starts at 0x236C1C. | [OFW-4.93 lv1 a:0x236C1C] |
| The handler then calls the DMA unmap function with the caller's partition and r3 to r6. | [OFW-4.93 lv1 a:0x3066AC-0x3066CC] |
| The handler returns the r3 of the DMA unmap function, and writes no other slot. | [OFW-4.93 lv1 a:0x3066D0] [OFW-4.93 lv1 a:0x306738] |
| The vector's entry zeroes the return slots. | [OFW-4.93 lv1 a:0x0C08] |

## The DMA unmap function

| Fact | Citation |
| --- | --- |
| The function first runs the access check. The first failure of its steps is the answer. | [OFW-4.93 lv1 a:0x2363E0] [OFW-4.93 lv1 a:0x236C64] |
| In the access check, bus 0 gets `DMA_UNMAP_NO_BUS_R3`, and a partition that did not open the device gets `DMA_UNMAP_NOT_OPEN_R3`. | [OFW-4.93 lv1 a:0x236420-0x236428] [OFW-4.93 lv1 a:0x236534-0x236538] |
| The function zero-extends a failed status of the access check and sets bit (mark + 31) for a mark other than 0. | [OFW-4.93 lv1 a:0x236C78-0x236C7C] [OFW-4.93 lv1 a:0x236CFC-0x236D18] |
| The function then looks up the device. For devices 0, 1 and 2 of bus 1, the lookup finds the device that `map_device_dma_region` finds. | [OFW-4.93 lv1 a:0x236C80] |
| A device that the lookup does not find gives -6, sign-extended, with no mark. | [OFW-4.93 lv1 a:0x236C98-0x236C9C] [OFW-4.93 lv1 a:0x236CD4] |
| The device's DMA unmap function starts at 0x226478. | [OFW-4.93 lv1 a:0x226478] |
| The function then calls the device's DMA unmap function with the device, the partition, r5, r6 and a mark. | [OFW-4.93 lv1 a:0x236C84-0x236CA0] |
| When that call gives 0, the function returns 0. | [OFW-4.93 lv1 a:0x236CA4-0x236CAC] |
| The function zero-extends a nonzero r3 of that call and sets bit (mark + 31) for a mark other than 0. | [OFW-4.93 lv1 a:0x236CB0-0x236CCC] |

## The device's DMA unmap function

| Fact | Citation |
| --- | --- |
| The function holds the device's lock at +88. | [OFW-4.93 lv1 a:0x2264BC-0x2264E0] |
| The function first finds the mapping that holds the bus address with the device's entry at +208. | [OFW-4.93 lv1 a:0x2264E4-0x22650C] [OFW-4.93 lv1 a:0x35C948-0x35C94C] [OFW-4.93 lv1 a:0x32D348-0x32D34C] |
| When no mapping holds the bus address, the answer is `DMA_UNMAP_NO_MAPPING_R3`. | [OFW-4.93 lv1 a:0x226680-0x22668C] |
| A mapping whose doubleword at +88 is not 0 then gets `LV1_BUSY`, zero-extended. | [OFW-4.93 lv1 a:0x226510-0x226518] [OFW-4.93 lv1 a:0x226654-0x226660] |
| A bus address other than the first byte of the mapping then gets `DMA_UNMAP_ADDRESS_R3`. | [OFW-4.93 lv1 a:0x22651C-0x226530] [OFW-4.93 lv1 a:0x226644-0x226650] |
| A length other than the length of the mapping then gets `DMA_UNMAP_LENGTH_R3`. | [OFW-4.93 lv1 a:0x226534-0x22653C] [OFW-4.93 lv1 a:0x226634-0x226640] |
| The function then finds the region of the bus address with the entry at +200, and checks that the bus address and the length are multiples of the region's page. A failure gets `DMA_UNMAP_ADDRESS_R3` or `DMA_UNMAP_LENGTH_R3`. | [OFW-4.93 lv1 a:0x226540-0x2265BC] |
| The function then clears the mark and calls the device's entry at +184. | [OFW-4.93 lv1 a:0x2265C0-0x2265E8] |
| The function returns the r3 of that entry, sign-extended. | [OFW-4.93 lv1 a:0x226600] |
| The DMA mapping function stores 0 at +88 of each mapping. | `DMA_MAP_CAPTURE` |
| The device's DMA map function checks the bus address and the length against the region's page. | [OFW-4.93 lv1 a:0x22732C-0x227358] |

## The DMA mapping lookup at +208

| Fact | Citation |
| --- | --- |
| The entry at +208 starts at 0x22709C. | [OFW-4.93 lv1 a:0x22709C] |
| The entry walks the device's region list at +96. | [OFW-4.93 lv1 a:0x2270AC-0x2270CC] |
| The entry gives the first mapping of the first region that holds a mapping of the bus address. The walk checks no partition. | [OFW-4.93 lv1 a:0x2270D0-0x227104] |
| A mapping holds the bus address when the address is in the mapping's range. The range starts at the region's bus address at +48 plus the mapping's offset at +40, and its length is at +56 of the mapping. | [OFW-4.93 lv1 a:0x225BF8-0x225C1C] [OFW-4.93 lv1 a:0x225C3C-0x225C60] |

## Device 0's DMA unmap entry at +184

| Fact | Citation |
| --- | --- |
| Device 0's entry at +184 starts at 0x2279D4. | [OFW-4.93 lv1 a:0x2279D4] [OFW-4.93 lv1 a:0x35C930-0x35C934] [OFW-4.93 lv1 a:0x32D468-0x32D46C] |
| The entry first gets the I/O address of the bus address from the entry at +120, and returns the failure of that entry at once. | [OFW-4.93 lv1 a:0x2279F8-0x227A28] |
| The entry then clears the IOPTEs with the entry at +136. The call gives the I/O address, the logical partition address at +80 of the mapping, the device's I/O id at +120, the flags 0x2000000000000000, the length at +56 of the mapping and the region's page. | [OFW-4.93 lv1 a:0x227A2C-0x227AA8] |
| When the entry at +136 gives 0, the entry unlinks the mapping from the region, destroys it and returns 0. | [OFW-4.93 lv1 a:0x227AAC-0x227AC4] [OFW-4.93 lv1 a:0x22584C-0x2258B4] |
| A failed clear also unlinks the mapping. | [OFW-4.93 lv1 a:0x227AEC-0x227B30] |
| After a failed clear, the entry returns 0 only when the doubleword at r13 - 26600 is not 0, the partition id at +80 of the object that it points to is 1 and is not the caller's, and the partition at +8 of the mapping is the caller's. | [OFW-4.93 lv1 a:0x227AEC-0x227B30] |
| The handler gives the id at +80 of that same object as the caller's partition. | [OFW-4.93 lv1 a:0x3066AC-0x3066C8] |

## The 4.93 kernel's calls of `unmap_device_dma_region`

| Fact | Citation |
| --- | --- |
| The kernel's unmap wrapper sends one call for each page of a range. | [OFW-4.93 lv2_kernel a:0x800000000007d430] [OFW-4.93 lv2_kernel a:0x800000000007d470-0x800000000007d4c4] |
| The undo paths of the map wrapper send one call for each page that the map wrapper mapped. | [OFW-4.93 lv2_kernel a:0x800000000007d6dc-0x800000000007d73c] [OFW-4.93 lv2_kernel a:0x800000000007d7b8-0x800000000007d818] |
| Each call gives the bus id and the device id in r3 and r4, the bus address of the page in r5 and the page size in r6. | [OFW-4.93 lv2_kernel a:0x800000000007d470-0x800000000007d4c4] [OFW-4.93 lv2_kernel a:0x800000000007d6dc-0x800000000007d73c] [OFW-4.93 lv2_kernel a:0x800000000007d7b8-0x800000000007d818] |
| The map wrapper maps each page with its own call. | [OFW-4.93 lv2_kernel a:0x800000000007d678-0x800000000007d6b4] |

## The DMA block list

| Fact | Citation |
| --- | --- |
| The method table of the DMA address allocator is the class 0x35C760, whose entry at +16 is the descriptor 0x32DA38 and whose entry at +24 is the descriptor 0x32DAB0. | [OFW-4.93 lv1 a:0x35C770-0x35C77F] [OFW-4.93 lv1 a:0x32DA38-0x32DA3C] [OFW-4.93 lv1 a:0x32DAB0-0x32DAB4] |
| The allocator keeps a list of blocks at +24. A block keeps the key of its owner at +8, the next block at +32, its start at +40, its size at +48, its page shift at +56, the head of its entry list at +64 and its page size at +88. | [OFW-4.93 lv1 a:0x22AD1C-0x22ADB4] |
| A block keeps the previous block at +24. | [OFW-4.93 lv1 a:0x22B1EC-0x22B1F8] |
| Each region of a block is a 64-byte entry that keeps the key at +8, its offset in the block at +16 and +40, its size at +48 and its block at +56. | [OFW-4.93 lv1 a:0x22AEC4-0x22AF04] |
| After boot, the entries of each block of the allocators of devices 0, 1 and 2 of bus 1 are the regions of `GAME_OS_DMA_REGIONS` that lie in the block, at their offsets, with their sizes and in offset order. | `DMA_ENTRIES_CAPTURE` |
| After boot, no block of these allocators holds an entry of lv1. | `DMA_ENTRIES_CAPTURE` |

## The DMA block search

| Fact | Citation |
| --- | --- |
| The search starts at 0x22AC9C. | [OFW-4.93 lv1 a:0x22AC9C] |
| The search gets the key, the size that `dma_region_rounded_size` gives and the page shift. | [OFW-4.93 lv1 a:0x22CFDC-0x22CFF0] |
| The alignment is the larger of the size and the block's page size. | [OFW-4.93 lv1 a:0x22AD60-0x22AD70] |
| The search walks the blocks in list order and skips a block whose key or page shift differs. | [OFW-4.93 lv1 a:0x22AD1C-0x22AD50] |
| In a block that holds no entry, the region fits at the block's start when the block's size holds it. | [OFW-4.93 lv1 a:0x22AFDC-0x22AFF0] |
| The first candidate is the end of the head entry, with the address (the block's start plus the offset) aligned up, and a candidate past the block's size ends the block. | [OFW-4.93 lv1 a:0x22AD74-0x22ADC0] |
| For each later entry, the region fits at the candidate when the entry starts at or after the candidate and the gap holds the size; otherwise the next candidate is the entry's end, aligned up, and a candidate past the block's size ends the block. | [OFW-4.93 lv1 a:0x22ADC4-0x22AE34] |
| After the last entry, the region fits at the candidate when the rest of the block holds the size. | [OFW-4.93 lv1 a:0x22AFF4-0x22B004] |
| The first fit is the answer. | [OFW-4.93 lv1 a:0x22AE58-0x22AE60] |
| The search inserts a new entry before the first entry with a larger offset. | [OFW-4.93 lv1 a:0x22AF08-0x22AF48] [OFW-4.93 lv1 a:0x22B008-0x22B02C] |

## A new DMA block

| Fact | Citation |
| --- | --- |
| When no block fits, the search asks the allocator's method at +24 for a new range. | [OFW-4.93 lv1 a:0x22B0B8-0x22B0E8] |
| The method at +24 starts at 0x22A6AC. | [OFW-4.93 lv1 a:0x22A6AC] |
| The method at +24 gets a segment count and a stride from the method at +16, and claims that many segments of the allocator's first range. | [OFW-4.93 lv1 a:0x22A720-0x22A738] |
| The method at +16 starts at 0x22A424. | [OFW-4.93 lv1 a:0x22A424] |
| For an owner key other than 1, the method at +16 takes the larger of the size and the page size. | [OFW-4.93 lv1 a:0x22A424-0x22A428] |
| The method at +16 multiplies that by a `scale` other than 0 and caps the product at `DMA_BLOCK_SIZE_MAX`. | [OFW-4.93 lv1 a:0x22A460-0x22A4C4] [OFW-4.93 lv1 a:0x22A4EC-0x22A4FC] |
| For a size above `DMA_BLOCK_SIZE_MAX` - 1, the method at +16 gives one segment of 256 MB for each started 256 MB. | [OFW-4.93 lv1 a:0x22A42C-0x22A45C] |
| The search makes a 96-byte block of the range with its start, the count at +72, the stride at +80, the size count x stride and the page size of the shift. | [OFW-4.93 lv1 a:0x22B0F4-0x22B188] |
| The compare method of the block class returns 0, and the search adds the new block at the tail of the list. | [OFW-4.93 lv1 a:0x22B184-0x22B1FC] [OFW-4.93 lv1 a:0x22B268-0x22B278] [OFW-4.93 lv1 a:0x35C748-0x35C74C] [OFW-4.93 lv1 a:0x32D8D0-0x32D8D4] [OFW-4.93 lv1 a:0x22A124-0x22A128] |
| The search places the region at the start of the new block. | [OFW-4.93 lv1 a:0x22B200-0x22B204] [OFW-4.93 lv1 a:0x22B25C-0x22B264] |

## The DMA bus address

| Fact | Citation |
| --- | --- |
| The pool function subtracts the pool's words at +168 and +176 from the found address and adds `DMA_BUS_OFFSET`. | [OFW-4.93 lv1 a:0x22D584-0x22D598] [OFW-4.93 lv1 a:0x22D6B8-0x22D6F0] |

## `put_iopte`

| Fact | Citation |
| --- | --- |
| Hypercall 15 reaches lv1's memory call thunk. | [OFW-4.93 lv1 a:0x2C89CC] |
| The descriptor of hypercall 15 names the worker. | [OFW-4.93 lv1 a:0x346C20] [OFW-4.93 lv1 a:0x2D8328] |
| The worker gives the caller's r3 to r7 and the I/O id check flag 1 to the IOPTE write function. | [OFW-4.93 lv1 a:0x2D833C-0x2D8354] |
| The worker stores the function's r3 as the caller's r3. | [OFW-4.93 lv1 a:0x2D835C] |

## The IOPTE write function

| Fact | Citation |
| --- | --- |
| The function checks the address space, the bus address, the I/O id, the flags, the owner of the I/O id and the segment, in this order, and the first failure is the answer. | [OFW-4.93 lv1 a:0x2D7E9C-0x2D7EE8] [OFW-4.93 lv1 a:0x2D7EEC-0x2D7F0C] [OFW-4.93 lv1 a:0x2D7F10-0x2D7F14] [OFW-4.93 lv1 a:0x2D7F18-0x2D7F34] [OFW-4.93 lv1 a:0x2D7F68-0x2D8068] [OFW-4.93 lv1 a:0x2D80C0-0x2D8198] |
| The function refuses an address space at or above the count with `IO_SEGMENT_NO_SPACE_R3`. | [OFW-4.93 lv1 a:0x2D7E9C-0x2D7EE8] [OFW-4.93 lv1 a:0x2D82C8-0x2D82D8] |
| The function refuses a bus address at or above 2 to the power of `IO_ADDRESS_SPACE_SHIFT` with `PUT_IOPTE_ADDRESS_R3`. | [OFW-4.93 lv1 a:0x2D7EEC-0x2D7F0C] [OFW-4.93 lv1 a:0x2D827C-0x2D828C] |
| The function refuses an I/O id above `PUT_IOPTE_IO_ID_MAX` with `PUT_IOPTE_IO_ID_R3`. | [OFW-4.93 lv1 a:0x2D7F10-0x2D7F14] [OFW-4.93 lv1 a:0x2D82DC-0x2D82EC] |
| The function refuses flags that set a bit outside `PUT_IOPTE_FLAGS_MASK` with `PUT_IOPTE_FLAGS_R3`. | [OFW-4.93 lv1 a:0x2D7F18-0x2D7F34] |
| The function checks the I/O id against lv1's table of I/O ids and the calling partition. | [OFW-4.93 lv1 a:0x2D7F68-0x2D8068] |
| The I/O id `PUT_IOPTE_FREE_IO_ID` passes at once. | [OFW-4.93 lv1 a:0x2D8058-0x2D805C] |
| The I/O id 0 passes when a lv1 global word is not 0. | [OFW-4.93 lv1 a:0x2D8040-0x2D8054] |
| Each I/O id passes for a partition whose byte at +152 is not 0. | [OFW-4.93 lv1 a:0x2D8060-0x2D8068] |
| Another I/O id that the partition does not own gets `LV1_ACCESS_VIOLATION` (-5), with r6 marked. | [OFW-4.93 lv1 a:0x2D806C-0x2D80A8] |
| Bits 28 and up of the bus address select a segment. | [OFW-4.93 lv1 a:0x2D80C4] |
| The function refuses a segment with no object, or with an owner other than the calling partition, with `PUT_IOPTE_NO_ENTRY_R3`. | [OFW-4.93 lv1 a:0x2D80C0-0x2D8198] [OFW-4.93 lv1 a:0x2D822C-0x2D8254] |
| The function calls the segment's write function with the offset of the bus address in the segment. | [OFW-4.93 lv1 a:0x2D6248] [OFW-4.93 lv1 a:0x2D819C-0x2D81AC] |
| The function turns a nonzero answer of the segment's write function into r3. | [OFW-4.93 lv1 a:0x2D81B0-0x2D8228] |
| An address failure gives `PUT_IOPTE_ADDRESS_R3`. | [OFW-4.93 lv1 a:0x2D827C-0x2D828C] [OFW-4.93 lv1 a:0x2D82A4-0x2D82B4] |
| A region failure gives `PUT_IOPTE_NO_ENTRY_R3`. | [OFW-4.93 lv1 a:0x2D8210-0x2D822C] |
| One other region answer gives `LV1_ALIGNMENT_ERROR` (-23) with no register marked. | [OFW-4.93 lv1 a:0x2D82F0-0x2D82FC] |
| One other region answer gives `LV1_ACCESS_VIOLATION` (-5) with r4 marked. | [OFW-4.93 lv1 a:0x2D8300-0x2D8310] |
| Each other value gives `LV1_INTERNAL_ERROR` (-32768) with no register marked. | [OFW-4.93 lv1 a:0x2D82B8-0x2D82C4] |

## The IOPTE segment write function

| Fact | Citation |
| --- | --- |
| The function refuses a logical partition address that is not aligned to the segment's page. | [OFW-4.93 lv1 a:0x2D62A0-0x2D62B4] [OFW-4.93 lv1 a:0x2D65D4-0x2D65E8] |
| The function refuses an offset at or above the segment's size. | [OFW-4.93 lv1 a:0x2D62B8-0x2D62C4] |
| The IOPTE write function gives `PUT_IOPTE_ADDRESS_R3` for each of these two refusals. | [OFW-4.93 lv1 a:0x2D81B0-0x2D81CC] [OFW-4.93 lv1 a:0x2D82A4-0x2D82B4] |
| When the flags set a bit of `IOPTE_PP_MASK`, the function finds the region of the partition that holds the logical partition address. | [OFW-4.93 lv1 a:0x2D62C8-0x2D62D4] [OFW-4.93 lv1 a:0x2D6564-0x2D6580] |
| An address that no region holds gets `PUT_IOPTE_NO_ENTRY_R3`. | [OFW-4.93 lv1 a:0x2D5964-0x2D5974] [OFW-4.93 lv1 a:0x2D5A58-0x2D5A70] [OFW-4.93 lv1 a:0x2D8210-0x2D822C] |
| Under the segment's lock, the function refuses a segment that is in release with the value 7. | [OFW-4.93 lv1 a:0x2D6310-0x2D631C] |
| When the flags set a bit of `IOPTE_PP_MASK`, the region's method gives the real address of the page. | [OFW-4.93 lv1 a:0x2D636C-0x2D63CC] |
| A nonzero answer of the region's method is the function's answer. | [OFW-4.93 lv1 a:0x2D6584-0x2D6594] |
| The function clears the page's old entry, if any, and invalidates the IOMMU's copy of it. | [OFW-4.93 lv1 a:0x2D63DC-0x2D6428] |
| When the flags set a bit of `IOPTE_PP_MASK`, the function writes the entry with the flags, the real address and the I/O id. | [OFW-4.93 lv1 a:0x2D6478-0x2D6498] |
| When the flags set no bit of `IOPTE_PP_MASK`, the page keeps no entry. | [OFW-4.93 lv1 a:0x2D6474] [OFW-4.93 lv1 a:0x2D65EC-0x2D65F0] |
| The function then returns 0. | [OFW-4.93 lv1 a:0x2D64F4] |

## The kernel's IOPTE calls

| Fact | Citation |
| --- | --- |
| The open of the 4.93 kernel's audio driver keeps the bus address of its I/O segment and the I/O id 1 in the driver's object. | [OFW-4.93 lv2_kernel a:0x800000000011A144-0x800000000011A15C] |
| The driver's import gives them to the kernel's IOPTE function with the flags word 0. | [OFW-4.93 lv2_kernel a:0x8000000000119DFC] [OFW-4.93 lv2_kernel a:0x8000000000119E18-0x8000000000119E20] |
| The kernel's IOPTE function turns the flags word 0 into `KERNEL_IOPTE_FLAGS`. | [OFW-4.93 lv2_kernel a:0x800000000007D1D0-0x800000000007D274] |
| For each page, the kernel's IOPTE function sends `put_iopte` with address space 0, the page's bus address, the page's logical partition address, the I/O id and the flags. | [OFW-4.93 lv2_kernel a:0x800000000007D380-0x800000000007D3C4] |
| After boot, each of the 32 pages of segment 0 on the reference console holds an entry with `KERNEL_IOPTE_FLAGS` and the I/O id 1. | `IO_SEGMENT_CAPTURE` |

## `allocate_io_segment`

| Fact | Citation |
| --- | --- |
| Hypercall 116 reaches lv1's memory call thunk. | [OFW-4.93 lv1 a:0x2C89CC] |
| The array at 0x362060 gives hypercall 116 the descriptor 0x346D10. | [OFW-4.93 lv1 a:0x362060-0x36206F] [OFW-4.93 lv1 a:0x346D10] |
| The descriptor names the worker at 0x2DA1F0. | [OFW-4.93 lv1 a:0x2DA1F0] |
| The thunk keeps the caller's r3 to r10 in its frame. | [OFW-4.93 lv1 a:0x2C8A10-0x2C8A2C] |
| The worker passes r3 as the I/O address space, r4 as the size, r5 as the page shift, the caller's partition, no fixed segment and the frame's slot of r4 for the bus address to the segment function at 0x2D9D20. | [OFW-4.93 lv1 a:0x2D9D20] [OFW-4.93 lv1 a:0x2DA20C-0x2DA234] |
| The worker stores the function's r3 as the caller's r3. | [OFW-4.93 lv1 a:0x2DA23C] |
| The thunk copies r4 to r10 from its frame. | [OFW-4.93 lv1 a:0x2C8B14-0x2C8B34] |

## The I/O segment function

| Fact | Citation |
| --- | --- |
| The function checks the address space, the size and the page shift, then takes a segment, in this order, and the first failure is the answer. | [OFW-4.93 lv1 a:0x2D9D38-0x2D9D98] [OFW-4.93 lv1 a:0x2D9E1C-0x2D9E70] [OFW-4.93 lv1 a:0x2D9E74-0x2D9E90] [OFW-4.93 lv1 a:0x2D9E98-0x2D9EE0] |
| The function refuses an address space at or above the count of lv1's I/O address spaces with `IO_SEGMENT_NO_SPACE_R3`. | [OFW-4.93 lv1 a:0x2D9D38-0x2D9D98] |
| The count is the word at the address that the TOC slot r2 - 8480 holds. | [OFW-4.93 lv1 a:0x2D9D38-0x2D9D98] |
| The reference console holds the count 1. | `IO_SEGMENT_CAPTURE` |
| The function refuses a size above `IO_SEGMENT_SIZE_MAX` with `IO_SEGMENT_SIZE_R3`. | [OFW-4.93 lv1 a:0x2D9E1C-0x2D9E70] |
| The function also refuses a size that is not below 2 to the power of `IO_ADDRESS_SPACE_SHIFT`. | [OFW-4.93 lv1 a:0x2D9E1C-0x2D9E70] |
| The function refuses a page shift that is not one of `IO_SEGMENT_PAGE_SHIFTS` with `IO_SEGMENT_PAGE_SHIFT_R3`. | [OFW-4.93 lv1 a:0x2D9E74-0x2D9E90] [OFW-4.93 lv1 a:0x2DA1D4-0x2DA1EC] |
| The function makes the segment object. | [OFW-4.93 lv1 a:0x2D9E98-0x2D9EE0] |
| The object takes the first free segment of the address space. | [OFW-4.93 lv1 a:0x2D953C-0x2D9550] |
| A segment above `IO_SEGMENT_INDEX_MAX` goes back to the free segments. | [OFW-4.93 lv1 a:0x2D960C-0x2D9610] [OFW-4.93 lv1 a:0x2D9780-0x2D9848] |
| The call then gets `LV1_BUSY` (-9), zero-extended. | [OFW-4.93 lv1 a:0x2D9974-0x2D9980] [OFW-4.93 lv1 a:0x2D9EF0-0x2D9F08] [OFW-4.93 lv1 a:0x2DA198-0x2DA1A4] |
| The function writes the segment's entry in the segment table of the address space. | [OFW-4.93 lv1 a:0x2D9FC0-0x2DA030] |
| The function stores `io_segment_address` of the segment in the slot of r4 and returns 0. | [OFW-4.93 lv1 a:0x2DA0F8-0x2DA108] |
| The function writes the slot of r4 only on the path that returns 0. | [OFW-4.93 lv1 a:0x2DA0F8-0x2DA104] |
| A failure to allocate the object or its page table gets `LV1_RESOURCE_SHORTAGE` (-2). | [OFW-4.93 lv1 a:0x2DA1C4-0x2DA1CC] |

## The I/O page shift check

| Fact | Citation |
| --- | --- |
| The check takes the page shifts 12 and 24 at once, and takes 16 and 20 when the two TOC slots that it compares differ. | [OFW-4.93 lv1 a:0x2B9DB0-0x2B9DFC] |
| The two slots and the slot after them hold the addresses 0x3298B2, 0x3298B3 and 0x3298B1. | [OFW-4.93 lv1 a:0x357230-0x357247] |

## The kernel's I/O segment call

| Fact | Citation |
| --- | --- |
| The kernel's audio driver passes the size 0x20000 and the flag of pages of 4 KB. | [OFW-4.93 lv2_kernel a:0x800000000011A108-0x800000000011A118] |
| The flag selects the page shift 12. | [OFW-4.93 lv2_kernel a:0x800000000007D188-0x800000000007D1A4] |
| The call sets the address space 0. | [OFW-4.93 lv2_kernel a:0x800000000007D13C-0x800000000007D148] |
| After boot, the reference console holds segment 0 with the partition's owner, the size 0x20000 and the page shift 12. | `IO_SEGMENT_CAPTURE` |
| After boot, the partition holds no other segment up to `IO_SEGMENT_INDEX_MAX`. | `IO_SEGMENT_CAPTURE` |

## `release_io_segment`

| Fact | Citation |
| --- | --- |
| Hypercall 117 reaches the memory call thunk of hypercall 116, and its descriptor names the worker. | [OFW-4.93 lv1 a:0x346C80] [OFW-4.93 lv1 a:0x2D8FF4] |
| The worker passes r3 as the I/O address space and r4 as the bus address to the release function, with the owner check on. | [OFW-4.93 lv1 a:0x2D890C] [OFW-4.93 lv1 a:0x2D9008-0x2D9018] |
| The worker stores the function's r3 as the caller's r3. | [OFW-4.93 lv1 a:0x2D9020] |

## The I/O segment release function

| Fact | Citation |
| --- | --- |
| The function refuses an address space at or above the count with `IO_SEGMENT_NO_SPACE_R3`. | [OFW-4.93 lv1 a:0x2D890C-0x2D894C] [OFW-4.93 lv1 a:0x2D8F38-0x2D8F48] |
| The function refuses a bus address at or above 2 to the power of `IO_ADDRESS_SPACE_SHIFT` with `IO_SEGMENT_RELEASE_RANGE_R3`. | [OFW-4.93 lv1 a:0x2D8950-0x2D8970] [OFW-4.93 lv1 a:0x2D8F4C-0x2D8F58] |
| The function refuses a bus address that is not the start of a segment with `IO_SEGMENT_RELEASE_NO_ENTRY_R3`. | [OFW-4.93 lv1 a:0x2D8974-0x2D897C] [OFW-4.93 lv1 a:0x2D8AB8-0x2D8AC4] |
| The function refuses a free segment with `IO_SEGMENT_RELEASE_NO_ENTRY_R3`. | [OFW-4.93 lv1 a:0x2D8980-0x2D899C] |
| A segment whose slot holds no object gets `IO_SEGMENT_RELEASE_NO_ENTRY_R3`. | [OFW-4.93 lv1 a:0x2D8A40-0x2D8A48] |
| The function refuses a segment of another owner, lv1's own segments of owner 0 among them, with `LV1_ACCESS_VIOLATION` (-5), with r4 marked. | [OFW-4.93 lv1 a:0x2D8A4C-0x2D8A9C] |
| The function refuses a segment that is already in release with `IO_SEGMENT_RELEASE_NO_ENTRY_R3`. | [OFW-4.93 lv1 a:0x2D8AA8-0x2D8AB4] [OFW-4.93 lv1 a:0x2D5DE4-0x2D5DF0] |
| The function makes these checks in the order of the rows above, and the first failure is the answer. | [OFW-4.93 lv1 a:0x2D890C-0x2D894C] [OFW-4.93 lv1 a:0x2D8950-0x2D8970] [OFW-4.93 lv1 a:0x2D8974-0x2D897C] [OFW-4.93 lv1 a:0x2D8980-0x2D899C] [OFW-4.93 lv1 a:0x2D8A4C-0x2D8A9C] [OFW-4.93 lv1 a:0x2D8AA8-0x2D8AB4] |
| The function removes the segment's I/O page table entries. | [OFW-4.93 lv1 a:0x2D5DF4-0x2D5F40] |
| The function clears the segment table entry. | [OFW-4.93 lv1 a:0x2D8B04-0x2D8B10] |
| The function clears the segment's slot. | [OFW-4.93 lv1 a:0x2D8BBC-0x2D8C14] |
| The function looks for the partition's record in the address space. | [OFW-4.93 lv1 a:0x2D8C20-0x2D8C44] |
| When the function finds the record, it marks the segment free. | [OFW-4.93 lv1 a:0x2D8C84-0x2D8D6C] [OFW-4.93 lv1 a:0x2CA544-0x2CA570] |
| The function then returns 0. | [OFW-4.93 lv1 a:0x2D8DC4] |
| When the function does not find the record, it returns 0 and the segment stays held. | [OFW-4.93 lv1 a:0x2D8F60-0x2D8F64] |

## `map_device_mmio_region`

| Fact | Citation |
| --- | --- |
| The live table's entry of hypercall 172 is the handler. | [OFW-4.93 lv1 a:0x306D64] |
| The handler keeps r3 to r7. | [OFW-4.93 lv1 a:0x306D78] [OFW-4.93 lv1 a:0x306D98-0x306DA4] |
| The handler refuses a bus id above `OPEN_DEVICE_BUS_MAX` with `MMIO_MAP_BUS_RANGE_R3`. | [OFW-4.93 lv1 a:0x306E04-0x306E08] [OFW-4.93 lv1 a:0x306ED8-0x306EE8] |
| The handler zeroes the return slot of r4, HSPRG0 - 0x6A38. It calls the map function with the caller's partition, r3 to r7 and the address of that slot. | [OFW-4.93 lv1 a:0x306E0C-0x306E44] |
| The map function starts at 0x237254. | [OFW-4.93 lv1 a:0x237254] |
| The handler returns the map function's r3. | [OFW-4.93 lv1 a:0x306E48] [OFW-4.93 lv1 a:0x306EB0] |
| The vector's entry zeroes the other return slots. | [OFW-4.93 lv1 a:0x0C08] |

## The MMIO map function

| Fact | Citation |
| --- | --- |
| The map function writes the return slot of r4 only on success. | [OFW-4.93 lv1 a:0x237300-0x237308] |
| The map function first calls the access check, which `network.md`, section `The access check`, gives. | [OFW-4.93 lv1 a:0x2363E0] [OFW-4.93 lv1 a:0x2372AC-0x2372B4] |
| For bus 0 the access check gives `MMIO_MAP_NO_BUS_R3`. For a partition that did not open the device, it gives `MMIO_MAP_NOT_OPEN_R3`. | [OFW-4.93 lv1 a:0x2363E0] [OFW-4.93 lv1 a:0x2372AC-0x2372B4] |
| The map function zero-extends a failed status, and sets bit (mark + 31) for a mark other than 0. | [OFW-4.93 lv1 a:0x237340-0x237390] |
| The map function then gives device 0 of bus 1 `MMIO_MAP_DEVICE_0_R3`. | [OFW-4.93 lv1 a:0x2372B8-0x2372BC] [OFW-4.93 lv1 a:0x237394-0x2373AC] |
| The map function then looks up the device. For bus 1, that lookup is the lookup of the access check. | [OFW-4.93 lv1 a:0x2372C0-0x2372D4] |
| The map function then calls the device's MMIO map function with the device, the partition, r5, r6, r7, two outputs and a mark. | [OFW-4.93 lv1 a:0x2372D8-0x2372F4] |
| The device's MMIO map function starts at 0x228BEC. | [OFW-4.93 lv1 a:0x228BEC] |
| The map function treats a nonzero r3 of the device's MMIO map function as a failed status of the access check. | [OFW-4.93 lv1 a:0x2372F8-0x2372FC] |
| On 0, the map function stores the logical partition address in the return slot of r4 and returns 0. | [OFW-4.93 lv1 a:0x237300-0x237308] |

## The device's MMIO map function

| Fact | Citation |
| --- | --- |
| The function holds the device's lock at +16. | [OFW-4.93 lv1 a:0x228C48-0x228C6C] |
| The function walks the 8 region slots at +24 of the device for the region whose bus address at +48 is r5. | [OFW-4.93 lv1 a:0x228C70-0x228CA0] |
| The function compares the bus address for equality. | [OFW-4.93 lv1 a:0x228C90-0x228C98] |
| When no region has that bus address, the answer is `MMIO_MAP_NO_REGION_R3`. | [OFW-4.93 lv1 a:0x228CA4-0x228CAC] |
| A size of 0 or above the region's size at +56 gets `MMIO_MAP_SIZE_R3`. | [OFW-4.93 lv1 a:0x228D04-0x228D14] [OFW-4.93 lv1 a:0x228DF4-0x228E00] |
| A page shift other than those of `MMIO_MAP_PAGE_SHIFTS` gets `MMIO_MAP_PAGE_SHIFT_R3`. | [OFW-4.93 lv1 a:0x228D18-0x228D34] [OFW-4.93 lv1 a:0x228DE4-0x228DF0] |
| The function then calls the device's entry at +128 with the bus address. | [OFW-4.93 lv1 a:0x228D38-0x228D5C] [OFW-4.93 lv1 a:0x35C8F8-0x35C8FC] [OFW-4.93 lv1 a:0x32E0F8-0x32E0FC] [OFW-4.93 lv1 a:0x22D9C0-0x22D9D0] |
| The entry at +128 gives the real address of the bus address, and returns 0 on each path. | [OFW-4.93 lv1 a:0x22BE1C-0x22BE68] |
| The function then calls the MMIO address function with the partition, the real address, the page shift, the size, an output and the mark. | [OFW-4.93 lv1 a:0x228D68-0x228D80] |
| The MMIO address function starts at 0x229CA8. | [OFW-4.93 lv1 a:0x229CA8] |
| A nonzero r3 of the MMIO address function is the answer. | [OFW-4.93 lv1 a:0x228D84-0x228D8C] |
| The function then calls the mapping function of the DMA path with the region, the partition, the region's bus address, the size, the logical partition address, and 1 in r9 and r10. | [OFW-4.93 lv1 a:0x228D90-0x228DB8] |
| The function then clears the mark, stores the logical partition address at +80 of the mapping, gives that address to the caller and returns 0. | [OFW-4.93 lv1 a:0x228DC8-0x228DE0] [OFW-4.93 lv1 a:0x228CB0-0x228CC4] |
| When the mapping function fails, the function frees the logical partition address and returns `LV1_RESOURCE_SHORTAGE` (-2). | [OFW-4.93 lv1 a:0x228DC4] [OFW-4.93 lv1 a:0x228E20-0x228E34] |

## The MMIO address function

| Fact | Citation |
| --- | --- |
| A size that is not a multiple of 2^(page shift) gets -17. | [OFW-4.93 lv1 a:0x229E08-0x229E1C] [OFW-4.93 lv1 a:0x22A01C-0x22A020] |
| For that size, the function stores the mark of r6 in the mark slot of the device's MMIO map function. | [OFW-4.93 lv1 a:0x22A01C-0x22A028] [OFW-4.93 lv1 a:0x228C44] [OFW-4.93 lv1 a:0x228D7C] |
| The device's MMIO map function answers that -17 with `MMIO_MAP_SIZE_R3`. | [OFW-4.93 lv1 a:0x228D84-0x228D8C] |
| The function takes the logical partition address from the partition's region allocator. | [OFW-4.93 lv1 a:0x229E78-0x229E80] |
| The function uses the allocator object of the partition's entry. | [OFW-4.93 lv1 a:0x229E50-0x229E74] |
| The function gives the address only on success. | [OFW-4.93 lv1 a:0x229F84-0x229F98] |
| The allocator takes the value of its counter and increments the counter. | [OFW-4.93 lv1 a:0x2CED84-0x2CED94] |
| The allocator makes the address from the size and that value, in the encoding of `crate::lv1::memory`. | [OFW-4.93 lv1 a:0x2CED40-0x2CED48] [OFW-4.93 lv1 a:0x2CED6C] [OFW-4.93 lv1 a:0x2CED98-0x2CEDA8] |
| After the boot, the rows of `GAME_OS_MMIO_MAPPINGS` hold the next four counter values after the kernel's earlier regions. | `MMIO_MAP_CAPTURE` `MMIO_LISTS_CAPTURE` `MMIO_DEVICE_2_CAPTURE` |

## The MMIO memory region

| Fact | Citation |
| --- | --- |
| The MMIO address function makes a 176-byte memory region of the partition. | [OFW-4.93 lv1 a:0x229E20-0x229E2C] [OFW-4.93 lv1 a:0x229E7C-0x229EA0] |
| The region keeps the logical partition address at +80. | [OFW-4.93 lv1 a:0x2CF4C8] |
| The region keeps the call's page shift at +160. | [OFW-4.93 lv1 a:0x229E84] [OFW-4.93 lv1 a:0x2CF4F8] |
| The region's live byte at +164 is 0. | [OFW-4.93 lv1 a:0x2CF490] [OFW-4.93 lv1 a:0x2CF4FC] |
| The region keeps the real address of `mmio_real_address` at +168. | [OFW-4.93 lv1 a:0x229EA8] |
| The region's class is in the TOC slot at r2 - 28088. | [OFW-4.93 lv1 a:0x229EA4-0x229EAC] [OFW-4.93 lv1 a:0x353280] |
| The function gives the region the class at r2 - 28080. | [OFW-4.93 lv1 a:0x229E3C] [OFW-4.93 lv1 a:0x229E94-0x229EA0] |
| The function then adds the region to the partition's regions. | [OFW-4.93 lv1 a:0x229F5C-0x229F80] |

## The page size check of an MMIO page

| Fact | Citation |
| --- | --- |
| `write_htab_entry` calls the method at +24 of the MMIO memory region's class with the page's offset in the region. | [OFW-4.93 lv1 a:0x35C6D8] [OFW-4.93 lv1 a:0x32D708] |
| The method first calls the method at +16 of the class. | [OFW-4.93 lv1 a:0x22985C-0x229880] [OFW-4.93 lv1 a:0x35C6D0] [OFW-4.93 lv1 a:0x32D6D8] |
| The method at +16 passes a region whose live byte is 0. | [OFW-4.93 lv1 a:0x229820-0x229828] |
| The method at +16 gives any other region the code 0x997997D2B58E3C01. | [OFW-4.93 lv1 a:0x229884-0x22989C] [OFW-4.93 lv1 a:0x229918] |
| The method then returns the code 0x997997D2B58E3C02 for a page shift above the shift at +160. | [OFW-4.93 lv1 a:0x2298A0-0x2298B8] [OFW-4.93 lv1 a:0x2298F0-0x2298F4] |
| `write_htab_entry` gives `WRITE_HTAB_MMIO_PAGE_SIZE_R3` for that code. | [OFW-4.93 lv1 a:0x2ED5C4-0x2ED5DC] [OFW-4.93 lv1 a:0x2ED60C-0x2ED618] |
| The method then gives the real address as the address at +168 plus the offset. | [OFW-4.93 lv1 a:0x2298BC-0x2298C8] |

## The mapping function for an MMIO region

| Fact | Citation |
| --- | --- |
| With r10 other than 0, the mapping function skips the range check. | [OFW-4.93 lv1 a:0x225E18] [OFW-4.93 lv1 a:0x225E5C] |
| The range check refuses a range outside the region. | [OFW-4.93 lv1 a:0x225F7C-0x225F84] [OFW-4.93 lv1 a:0x225FE4-0x225FF4] |
| The range check refuses a range that overlaps a mapping of the region. | [OFW-4.93 lv1 a:0x225FF8-0x226048] |
| The mapping function makes a 96-byte allocation for the mapping. | [OFW-4.93 lv1 a:0x225E60-0x225E74] |
| The mapping function keeps r9 in the byte at +64 of the mapping. | [OFW-4.93 lv1 a:0x225E9C] |
| The mapping function stores the logical partition address at +48 of the mapping and the length at +56. | [OFW-4.93 lv1 a:0x225E88] [OFW-4.93 lv1 a:0x225E94-0x225E98] |

## The MMIO region list

| Fact | Citation |
| --- | --- |
| The region function stores region i of a device in the slot at +24 + 8 x i of the device. | [OFW-4.93 lv1 a:0x227F4C-0x227FC8] |
| The region function makes each region an 80-byte object with the page shift 20. | [OFW-4.93 lv1 a:0x227F4C-0x227FC8] |
| On the console, the slots of device 1 hold the regions of `MMIO_REGIONS`. | `MMIO_MAP_CAPTURE` |
| On the console, the slots of device 2 hold the regions of `MMIO_REGIONS`. | `MMIO_DEVICE_2_CAPTURE` |

## The MMIO device index

| Fact | Citation |
| --- | --- |
| lv1's init passes a device's index in r4 to the device constructor. | [OFW-4.93 lv1 a:0x3A972C] [OFW-4.93 lv1 a:0x3A9768-0x3A9780] |
| The constructor stores the index as the word at +128 of the device. | [OFW-4.93 lv1 a:0x22DD94] [OFW-4.93 lv1 a:0x22DDD8] |

## The MMIO real address

| Fact | Citation |
| --- | --- |
| The device's entry at +128 passes the device's index at +128 to lv1's real address function. | [OFW-4.93 lv1 a:0x22D9C0-0x22D9D0] |
| The real address function adds `MMIO_REAL_BASE` to the bus address. For `MMIO_BUS_DOUBLEWORD_INDEX` only, it also adds the doubleword at +480 of the bus object. | [OFW-4.93 lv1 a:0x22BE1C-0x22BE68] |

## The close entry's MMIO unmap

| Fact | Citation |
| --- | --- |
| The close entry that devices 0, 1 and 2 of bus 1 share removes the caller's MMIO mappings. | [OFW-4.93 lv1 a:0x2292EC] [OFW-4.93 lv1 a:0x229680-0x229688] |
| For each region of the device, the close entry frees the logical partition address of each mapping of the caller, and unlinks and destroys the mapping. | [OFW-4.93 lv1 a:0x229360-0x229448] |

## `unmap_device_mmio_region`

| Fact | Citation |
| --- | --- |
| The live table's entry of hypercall 173 is the handler. | [OFW-4.93 lv1 a:0x306C10] |
| The handler keeps r3 to r5. | [OFW-4.93 lv1 a:0x306C24] [OFW-4.93 lv1 a:0x306C3C-0x306C40] |
| The handler refuses a bus id above `OPEN_DEVICE_BUS_MAX` with `MMIO_UNMAP_BUS_RANGE_R3`. | [OFW-4.93 lv1 a:0x306CA0-0x306CA4] [OFW-4.93 lv1 a:0x306D50-0x306D60] |
| The handler calls the unmap function with the caller's partition and r3 to r5. | [OFW-4.93 lv1 a:0x306CA8-0x306CC4] |
| The unmap function starts at 0x237168. | [OFW-4.93 lv1 a:0x237168] |
| The handler returns the unmap function's r3, and writes no other return slot. | [OFW-4.93 lv1 a:0x306CC8] [OFW-4.93 lv1 a:0x306D30] |
| The vector's entry zeroes the return slots. | [OFW-4.93 lv1 a:0x0C08] |

## The MMIO unmap function

| Fact | Citation |
| --- | --- |
| The unmap function first calls the access check, which `network.md`, section `The access check`, gives. | [OFW-4.93 lv1 a:0x2363E0] [OFW-4.93 lv1 a:0x2371A0-0x2371B0] |
| For bus 0 the access check gives `MMIO_UNMAP_NO_BUS_R3`. For a partition that did not open the device, it gives `MMIO_UNMAP_NOT_OPEN_R3`. | [OFW-4.93 lv1 a:0x2363E0] [OFW-4.93 lv1 a:0x2371A0-0x2371B0] |
| The unmap function zero-extends a failed status, and sets bit (mark + 31) for a mark other than 0. | [OFW-4.93 lv1 a:0x2371F0-0x23720C] |
| The unmap function then gives device 0 of bus 1 `MMIO_UNMAP_DEVICE_0_R3`. | [OFW-4.93 lv1 a:0x2371B4-0x2371B8] [OFW-4.93 lv1 a:0x237238-0x237250] |
| The unmap function then looks up the device. For bus 1, that lookup is the lookup of the access check. | [OFW-4.93 lv1 a:0x2371BC-0x2371D0] |
| The unmap function then calls the device's MMIO unmap function with the device, the partition, r5 and a mark. | [OFW-4.93 lv1 a:0x2371D4-0x2371E0] |
| The device's MMIO unmap function starts at 0x228AC4. | [OFW-4.93 lv1 a:0x228AC4] |
| The unmap function treats a nonzero r3 of the device's MMIO unmap function as a failed status of the access check. On 0 it returns 0. | [OFW-4.93 lv1 a:0x2371E4-0x2371EC] |

## The device's MMIO unmap function

| Fact | Citation |
| --- | --- |
| The function holds the device's lock at +16. | [OFW-4.93 lv1 a:0x228B00-0x228B24] |
| The function walks the 8 region slots at +24 of the device, and calls the find function with each slot's region, the partition and r5. The walk does not skip an empty slot. | [OFW-4.93 lv1 a:0x228B28-0x228B54] |
| When no slot gives a mapping, the answer is `MMIO_UNMAP_NO_MAPPING_R3`. | [OFW-4.93 lv1 a:0x228B58-0x228B60] [OFW-4.93 lv1 a:0x228B78] |
| For the first mapping found, the function frees the address r5 in the partition. | [OFW-4.93 lv1 a:0x228BA8-0x228BB8] |
| The function then unlinks and destroys the mapping. | [OFW-4.93 lv1 a:0x228BBC-0x228BC0] |
| The answer is the status of the free. | [OFW-4.93 lv1 a:0x228BC4-0x228BCC] [OFW-4.93 lv1 a:0x228B78] |

## The MMIO mapping find function

| Fact | Citation |
| --- | --- |
| The find function reads the list of mappings at +72 of the region. | [OFW-4.93 lv1 a:0x225B14-0x225B1C] |
| The find function gives the first mapping whose partition at +8 is the caller's and whose range holds r5. | [OFW-4.93 lv1 a:0x225B30-0x225B54] |
| The next mapping is at +32 of a mapping. | [OFW-4.93 lv1 a:0x225B58-0x225B60] |
| An empty slot holds 0. For it, the find function reads the doubleword at lv1's address 72 as the list. | [OFW-4.93 lv1 a:0x225B14-0x225B1C] |
| lv1's image holds 0 at address 72. | [OFW-4.93 lv1 a:0x48-0x4C] |

## The MMIO free

| Fact | Citation |
| --- | --- |
| The free starts at 0x22996C. | [OFW-4.93 lv1 a:0x22996C] |
| The free gives -6 for an address that its allocator does not hold. | [OFW-4.93 lv1 a:0x2299C4-0x2299CC] [OFW-4.93 lv1 a:0x229AC0-0x229AF8] |
| The free gives -8 for a region whose class is not the class at r2 - 28080. | [OFW-4.93 lv1 a:0x229B00-0x229B10] |
| Before the release, the free calls a method of each user of the region on two lists. | [OFW-4.93 lv1 a:0x229B50-0x229B84] [OFW-4.93 lv1 a:0x2CFCBC-0x2CFD98] |
| The free returns 0 when the release returns 0. | [OFW-4.93 lv1 a:0x229BF0-0x229C3C] |

## The storage bus lookup

| Fact | Citation |
| --- | --- |
| The open function sends bus 4 to the lookup. | [OFW-4.93 lv1 a:0x237714-0x237718] |
| The lookup for bus 4 reads the storage bus object. | [OFW-4.93 lv1 a:0x2365B0-0x2365B4] |
| The lookup reads the object from the global that the TOC slot at r2 - 26656 locates. | [OFW-4.93 lv1 a:0x2365E0-0x2365E8] |
| The TOC slot at r2 - 26656 holds 0x368388. | [OFW-4.93 lv1 a:0x353818-0x35381C] |
| For a device id up to 6, the lookup returns the object's doubleword at 3816 + 8 x device. | [OFW-4.93 lv1 a:0x236604-0x23661C] |
| For `STORAGE_BUS_DEVICE`, the lookup returns the storage bus object. | [OFW-4.93 lv1 a:0x2365F0-0x2365FC] |
| For any other device id, the lookup returns 0 and reads nothing of the object. | [OFW-4.93 lv1 a:0x2365F4-0x2365F8] |
| For a device id above `STORAGE_DEVICE_ID_MAX` other than `STORAGE_BUS_DEVICE`, the lookup gives 0. | [OFW-4.93 lv1 a:0x2365F0-0x2365F8] |
| For a lookup that gives 0, the open function returns `OPEN_DEVICE_NO_DEVICE_R3`. | [OFW-4.93 lv1 a:0x237600] [OFW-4.93 lv1 a:0x237780-0x237790] |
| For a bus other than 1, the open function calls the method at +24 of the object's method table with the object, the caller's partition and the call's r5. | [OFW-4.93 lv1 a:0x23760C-0x237630] |
| The open function returns that method's r3 zero-extended. | [OFW-4.93 lv1 a:0x23760C-0x237630] |
| The open function clears the high word of the method's r3. | [OFW-4.93 lv1 a:0x237630] |

## The storage bus object

| Fact | Citation |
| --- | --- |
| The constructor of the storage bus object starts at 0x259280. | [OFW-4.93 lv1 a:0x259280] |
| The constructor stores the method table at +0. | [OFW-4.93 lv1 a:0x259298] [OFW-4.93 lv1 a:0x2592AC] |
| The TOC slot that the constructor reads holds 0x35DD30. | [OFW-4.93 lv1 a:0x354670-0x354674] |
| The constructor sets the byte at +3496 to 1. | [OFW-4.93 lv1 a:0x25929C-0x2592A4] |
| The constructor clears the lock word at +3576 and the record list at +3552. | [OFW-4.93 lv1 a:0x2592BC-0x2592DC] |

## The storage bus open method

| Fact | Citation |
| --- | --- |
| The method at +24 of the storage bus object is the open method. | [OFW-4.93 lv1 a:0x35DD48-0x35DD4C] [OFW-4.93 lv1 a:0x335568-0x33556C] |
| The open method holds the lock at +3576. | [OFW-4.93 lv1 a:0x259070-0x259094] |
| The open method calls the partition check. | [OFW-4.93 lv1 a:0x2545A4] [OFW-4.93 lv1 a:0x259098-0x2590A0] |
| When the check returns a nonzero status, the open method returns that status sign-extended. | [OFW-4.93 lv1 a:0x2590A4-0x2590C4] |
| The open method sign-extends a -9 of the check. | [OFW-4.93 lv1 a:0x2590C4] |
| Otherwise the open method allocates a 1416-byte record. When the allocation fails, it returns -2, and the slot that the check took stays taken. | [OFW-4.93 lv1 a:0x2590E8-0x2590F8] [OFW-4.93 lv1 a:0x259278] |
| The open method fills the record with sixteen 80-byte entries from +88 and a list of them at +1368. | [OFW-4.93 lv1 a:0x2590FC-0x2591FC] |
| The open method keeps the partition at +40 of the record, links the record into the list at +3552 and returns 0. | [OFW-4.93 lv1 a:0x259204-0x259258] |

## The storage partition check

| Fact | Citation |
| --- | --- |
| The partition check reads lpar 1's `ss.laid` node for the partition. | [OFW-4.93 lv1 a:0x2545B8-0x2545D0] [OFW-4.93 lv1 a:0x31CE9C-0x31CEF8] |
| A failed read gives -4. | [OFW-4.93 lv1 a:0x2546EC-0x2546F8] |
| The check then tests the byte at +3496 and the partition's authority id. A failed test gives -6 or -4. | [OFW-4.93 lv1 a:0x2545DC-0x2545F4] [OFW-4.93 lv1 a:0x254694-0x2546E8] [OFW-4.93 lv1 a:0x25473C-0x25475C] |
| The check then keeps the partition at +112 and sets the byte at +108. | [OFW-4.93 lv1 a:0x2545F8-0x254600] |
| The check then holds the lock at +2536 and tests two 64-byte slots, at +2544 and then at +2608. A free slot ends the test. | [OFW-4.93 lv1 a:0x254604-0x254660] |
| A used slot that holds the caller's partition gives -9. | [OFW-4.93 lv1 a:0x254734] |
| Two used slots that hold other partitions give -2. | [OFW-4.93 lv1 a:0x254658] |
| Otherwise the check takes the free slot. It keeps the partition at +0 and the call's r5 at +8, sets the byte at +16 and returns 0. | [OFW-4.93 lv1 a:0x254710-0x25472C] [OFW-4.93 lv1 a:0x254664-0x254678] |
| The check returns its status sign-extended. | [OFW-4.93 lv1 a:0x254678] |
| Later lv1 paths test the sign of the r5 that the slot keeps. | [OFW-4.93 lv1 a:0x254884-0x25488C] [OFW-4.93 lv1 a:0x255D30-0x255D38] |

## The 4.93 kernel's open of the storage bus

| Fact | Citation |
| --- | --- |
| The 4.93 kernel opens the storage bus with r3 = 4, r4 = -1 and r5 = 0, and continues only when r3 is 0. | [OFW-4.93 lv2_kernel a:0x80000000000ae100-0x80000000000ae118] |
| After the boot, lv1 holds the storage bus open for the game OS partition. | `STORAGE_BUS_OPEN_CAPTURE` |
| After the boot, the byte at +3496 is 1, and the game OS partition's slot keeps r5 = 0. | `STORAGE_BUS_OPEN_CAPTURE` |
| After the boot, the game OS partition's record is in the list. | `STORAGE_BUS_OPEN_CAPTURE` |
| After the boot, the first slot holds partition 1. | `STORAGE_BUS_OPEN_CAPTURE` |

## The open of a storage device

| Fact | Citation |
| --- | --- |
| For a device id up to 6, the lookup returns the device object at +3816 + 8 x id of the storage bus object. | [OFW-4.93 lv1 a:0x236604-0x23661C] |
| The open function then calls the method at +24 of the device object's method table with the device object, the caller's partition and the call's r5, and returns that method's r3 zero-extended. | [OFW-4.93 lv1 a:0x23760C-0x237630] |
| The entry at +24 of device 0's method table, 0x35E518, holds the descriptor 0x334BF0. | [OFW-4.93 lv1 a:0x35E530-0x35E534] |
| The entry at +24 of device 1's method table, 0x35E6E8, holds the descriptor 0x334BF0. | [OFW-4.93 lv1 a:0x35E700-0x35E704] |
| The entry at +24 of device 2's method table, 0x35E370, holds the descriptor 0x334BF0. | [OFW-4.93 lv1 a:0x35E388-0x35E38C] |
| The entry at +24 of device 3's method table, 0x35E1C8, holds the descriptor 0x334BF0. | [OFW-4.93 lv1 a:0x35E1E0-0x35E1E4] |
| The entry at +24 of device 4's method table, 0x35DFF8, holds the descriptor 0x334BF0. | [OFW-4.93 lv1 a:0x35E010-0x35E014] |
| On the console, the method tables of the five devices of the 4.93 bus table match these reads. | `STORAGE_DEVICE_OPEN_CAPTURE` |
| The descriptor's entry is the partition check of the storage bus. | [OFW-4.93 lv1 a:0x334BF0-0x334BF4] |
| The second step of the check needs the device object's byte at +3496 to be set. | [OFW-4.93 lv1 a:0x2545DC-0x2545E4] |
| The second step also needs the doubleword at +2352 of the object at +144 of the device object to be other than 0, or the method at +296 of the device's table to return a value other than 0. | [OFW-4.93 lv1 a:0x2545E8-0x2545F4] [OFW-4.93 lv1 a:0x254694-0x2546B4] |
| When the second test fails, the check passes for two authority ids. | [OFW-4.93 lv1 a:0x2546B8-0x2546E8] |
| When the byte at +3496 is clear, the check lets one authority id go on to the second test, and returns -6 for each other id. | [OFW-4.93 lv1 a:0x25473C-0x25475C] |
| After the boot to the XMB, each device's byte at +3496 is 1, its byte at +108 is 1 and its +112 holds partition 2. | `STORAGE_DEVICE_OPEN_CAPTURE` |
| After the boot, for devices 0, 2 and 3, slot 0 holds partition 2 with r5 = 0x8000000000000000, and slot 1 is free. | `STORAGE_DEVICE_OPEN_CAPTURE` |
| After the boot, for devices 1 and 4, slot 0 holds partition 1 with r5 = 0, and slot 1 holds partition 2 with r5 = 0x8000000000000000. | `STORAGE_DEVICE_OPEN_CAPTURE` |

## The 4.93 kernel's open of a storage device

| Fact | Citation |
| --- | --- |
| The kernel's device object opens the device whose id is at +152 of the object, on the bus whose id is at +144, with r5 = 0x8000000000000000. | [OFW-4.93 lv2_kernel a:0x80000000000ac0fc-0x80000000000ac120] |
| The object's constructor copies the bus id and the device id from +0 and +8 of the kernel's device record. | [OFW-4.93 lv2_kernel a:0x80000000000a98c8-0x80000000000a98e8] |

## The first use of a DMA allocator

| Fact | Citation |
| --- | --- |
| lv1 makes the partition's allocator on its first call, with an empty block list. | [OFW-4.93 lv1 a:0x22CCA8-0x22CCB0] [OFW-4.93 lv1 a:0x22CD88-0x22CD90] [OFW-4.93 lv1 a:0x22A204] |

## The MMIO region counter after a close

| Fact | Citation |
| --- | --- |
| The region function increments the counter at the allocator's base plus 8. | [OFW-4.93 lv1 a:0x2CED64] [OFW-4.93 lv1 a:0x2CED84-0x2CED94] |
| The close entry's MMIO step frees the mapping's address. | [OFW-4.93 lv1 a:0x229420-0x229434] |
| The MMIO free and the MMIO address function use the same allocator base. | [OFW-4.93 lv1 a:0x229AC0-0x229AF0] [OFW-4.93 lv1 a:0x229E40-0x229E78] |
| The free of the address reads the word at the base and finds the address in the set at the base plus 16. | [OFW-4.93 lv1 a:0x2CE5E4-0x2CE710] [OFW-4.93 lv1 a:0x2CE38C-0x2CE5E0] |
| The code of the free of the address and of the find stores only to the stack, to the lock of the region object and to links of the set's nodes. | [OFW-4.93 lv1 a:0x2CE5E4-0x2CE710] [OFW-4.93 lv1 a:0x2CE38C-0x2CE5E0] |
| The free of the address calls the method at +16 of the region object's class. | [OFW-4.93 lv1 a:0x2CE6AC-0x2CE6C8] [OFW-4.93 lv1 a:0x35C6D0] [OFW-4.93 lv1 a:0x32D6D8] |
| The method at +16 reads the live byte at +164 and stores nothing. | [OFW-4.93 lv1 a:0x229820-0x229828] |
| One function that the free of the address and the find call directly works on the region object. | [OFW-4.93 lv1 a:0x2CE674-0x2CE67C] |
| The close calls that same function on the region object. | [OFW-4.93 lv1 a:0x229B78-0x229B84] |
| The close then calls the release of the region object. | [OFW-4.93 lv1 a:0x229BF0-0x229BF8] [OFW-4.93 lv1 a:0x2D07B8-0x2D07D0] [OFW-4.93 lv1 a:0x2D0810-0x2D0824] |
