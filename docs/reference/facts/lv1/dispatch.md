# The hypercall vector

The facts of lv1's `sc` vector and of what surrounds every hypercall:
the vector's entry and its table, the `rfid` and `hrfid` returns and
the registers that they leave, the external interrupt raise on a
return, lv1's external interrupt handler, the interprocessor and device
interrupts that lv1 mediates, and the decrementer wake of a paused
thread. They come from the decrypted 4.93 `lv1.self` and the `lv1.self`
of each earlier firmware that a row names, read with
`cellgov dev disasm`, from captures of the reference console, and from
the Cell hardware documents. The code is in the crate root of
`cellgov_lv1`, and the ABI facts are in `cellgov_ps3_abi::lv1::dispatch`,
`cellgov_ps3_abi::lv1::table` and `cellgov_ps3_abi::lv1::interrupt_mask`.
The copy of a dispatcher service's reply words into the return slots is
in [device_bus.md](device_bus.md), section `allocate_io_segment`, and
the stack of the vector's handlers is in [spe.md](spe.md).
[../README.md](../README.md) gives the form of a page.

## The sc vector

| Fact | Citation |
| --- | --- |
| The vector's entry `dcbz` zeroes the 128-byte block at HSPRG0 - 0x6A80, which holds the return slots of r3 to r10 when HSPRG0 is 128-byte aligned. | [OFW-4.93 lv1 a:0x0C00-0x0C08] |
| The vector moves the code address of the table entry into CTR. | [OFW-4.93 lv1 a:0x0F68-0x0F80] |
| A handler that lv1 calls directly writes only the return slots of its outputs, as hypercall 74 does. | [OFW-4.93 lv1 a:0x2EBDA8-0x2EBDC4] |
| After a problem-state call whose answer writes only the r3 slot, r4 to r10 are 0. | `lv1_problem_state_sc` |

## The rfid return

| Fact | Citation |
| --- | --- |
| A number past the end of the table returns through `rfid`, which loads no register of r4 to r10 and writes no LR or CTR. | [OFW-4.93 lv1 a:0x0C44-0x0C58] |
| The vector puts the table base in r12 before the return. | [OFW-4.93 lv1 a:0x0C30] |
| The vector compares the number with the entry count, unsigned, in CR0. | [OFW-4.93 lv1 a:0x0C34] |
| The vector puts the number shifted left by 3 in r11. | [OFW-4.93 lv1 a:0x0C3C] |
| The `rfid` return makes no test of the status shadow. | [OFW-4.93 lv1 a:0x0C44-0x0C58] |
| The reference console shows the registers that the `rfid` return leaves for a problem-state caller. | `lv1_sc_return_registers` |

## The hrfid return

| Fact | Citation |
| --- | --- |
| Every number in the table returns through `hrfid`, after its handler or the vector's problem-state refusal. | [OFW-4.93 lv1 a:0x1038-0x107C] |
| The `hrfid` return loads r11 and r12 from the saved pc and MSR. | [OFW-4.93 lv1 a:0x1038-0x103C] |
| The `hrfid` return loads r3 to r10 from the return slots. | [OFW-4.93 lv1 a:0x1040-0x1068] |
| The `hrfid` return compares the decrementer request with 0, and can then call the function that sets the decrementer to 0. | [OFW-4.93 lv1 a:0x104C-0x1050] |
| The `hrfid` return writes HSRR0 and HSRR1. | [OFW-4.93 lv1 a:0x1070-0x1074] |
| The vector compares `MSR[PR]` with 1, signed, in CR1. | [OFW-4.93 lv1 a:0x0F9C] |
| The reference console shows the registers that the `hrfid` return leaves for a problem-state caller. | `lv1_sc_return_registers` |

## The external interrupt raise

| Fact | Citation |
| --- | --- |
| The `hrfid` return ANDs the caller's status shadow with its mask, and raises the caller's external interrupt for a nonzero result. | [OFW-4.93 lv1 a:0x0FC4-0x101C] [OFW-4.93 lv1 a:0x1010-0x101C] |
| With a saved `MSR[EE]` of 0, the raise sets LPCR\[MER\] and changes no saved register. | [OFW-4.93 lv1 a:0x18E0-0x18EC] [OFW-4.93 lv1 a:0x191C-0x1924] [OFW-4.93 lv1 a:0x191C-0x1928] |
| With a saved `MSR[EE]` of 1, the raise enters the thread's external interrupt vector. | [OFW-4.93 lv1 a:0x18E0-0x1918] |
| The raise writes SRR0 and SRR1 from the pc and MSR that the vector saved at entry. | [OFW-4.93 lv1 a:0x18F0-0x18F8] |
| The raise replaces the saved pc and MSR with the vector and the new MSR. | [OFW-4.93 lv1 a:0x190C-0x1914] |

## The external interrupt handler

| Fact | Citation |
| --- | --- |
| The handler makes no shadow test for a thread in hypervisor state. | [OFW-4.93 lv1 a:0x1A48-0x1A60] |
| The handler runs its decrementer steps before the shadow test. | [OFW-4.93 lv1 a:0x1A04] [OFW-4.93 lv1 a:0x1A68] |
| The handler drains the thread's interrupt pending port and tests the decrementer. | [OFW-4.93 lv1 a:0x2C632C-0x2C6334] |
| For a negative decrementer, the handler sets the decrementer to 0x7FFFFFFF and then to 0. | [OFW-4.93 lv1 a:0x2C636C-0x2C637C] [OFW-4.93 lv1 a:0x1B88-0x1BA0] |
| With the byte at +1832 set, the path of a negative decrementer gives the take the saved pc 0x28B8. | [OFW-4.93 lv1 a:0x1BA4-0x1BBC] [OFW-4.93 lv1 a:0x1840-0x1868] |
| The handler reloads the LPCR, which clears LPCR\[MER\]. | [OFW-4.93 lv1 a:0x1A5C] |
| The handler tests the status shadow against the mask, and skips the vector entry when they share no bit. | [OFW-4.93 lv1 a:0x1A84-0x1AD4] |
| With a shared bit and `MSR[EE]` = 0, the handler sets LPCR\[MER\]. | [OFW-4.93 lv1 a:0x187C] [OFW-4.93 lv1 a:0x18D0-0x18DC] |
| The vector entry compares SRR0 with the trampoline slot, and enters no vector for `MEDIATED_UNDELIVERED_PC`. | [OFW-4.93 lv1 a:0x188C-0x18A8] [OFW-4.93 lv1 a:0x1898-0x18A8] |
| The vector entry clears MSR bits 48 to 63 in the vector's MSR. | [OFW-4.93 lv1 a:0x1898-0x18A4] [OFW-4.93 lv1 a:0x1898-0x18A8] |
| The handler's tail reloads HSRR0, HSRR1, SRR0 and SRR1 from the values that it saved at entry, unless the vector entry changed them. | [OFW-4.93 lv1 a:0x1AF8-0x1B10] [OFW-4.93 lv1 a:0x1B2C-0x1B40] |
| The tail's `hrfid` returns to the thread. | [OFW-4.93 lv1 a:0x1B84] |
| lv1 sets the byte at +1833 when it opens a bracket of its own code, and clears it when it closes that bracket. | [OFW-4.93 lv1 a:0x305024-0x305044] [OFW-4.93 lv1 a:0x304F14-0x304F18] |
| lv1 can set the byte at +1832. | [OFW-4.93 lv1 a:0x304ECC-0x304ED0] |
| With +1833 clear, the byte at +1832 changes the take only on the path of a negative decrementer. | [OFW-4.93 lv1 a:0x1880-0x18CC] [OFW-4.93 lv1 a:0x1B88-0x1BBC] |
| The byte at +1826 asks the thread to switch to another lv1 context. | [OFW-4.93 lv1 a:0x1A6C-0x1A7C] |

## The interprocessor interrupt

| Fact | Citation |
| --- | --- |
| lv1 sends the interprocessor interrupt also to a thread that is in lv1 itself. | [OFW-4.93 lv1 a:0x2C663C-0x2C6650] [OFW-4.93 lv1 a:0x2C2D24-0x2C2D44] |
| In hypervisor state, a thread takes a direct external interrupt only with MSR\[EE\] = 1. | [CBEA p:311 s:E.2] |
| With LPCR\[LPES0\] = 0, a thread outside hypervisor state takes a direct external interrupt whatever its MSR\[EE\]. | [CBEA p:311 s:E.2] |
| The IIC merges a second interrupt of the same priority into the pending one. | [CBE-Handbook p:268 s:9.6.2.4] |

## The device interrupt

| Fact | Citation |
| --- | --- |
| lv1's external interrupt handler drains the thread's interrupt pending port. | [OFW-4.93 lv1 a:0x2C2E84-0x2C2EBC] |
| For each entry, the handler takes bits 52 to 55, the low four bits of the interrupt source field. | [OFW-4.93 lv1 a:0x2C2F18] |
| The interrupt source field names the unit that sent the interrupt. | [CBEA p:260 s:21.3] |
| The handler calls the function that a table of the IIC object gives for that source. | [OFW-4.93 lv1 a:0x2C2F24-0x2C2F50] |
| lv1's poll of the device interrupt controller gives a bound outlet its event. | [OFW-4.93 lv1 a:0x2C0CBC-0x2C0CF4] |
| lv1's setup registers the poll, with the system's device interrupt table, as the function for source 11 in an interrupt object of each of the two hardware threads. | [OFW-4.93 lv1 a:0x3155AC-0x315620] |
| The registration writes the entry layout that the handler's call reads. | [OFW-4.93 lv1 a:0x3AE968-0x3AE98C] |

## The decrementer wake

| Fact | Citation |
| --- | --- |
| lv1 arms a timer for a paused thread as it saves the thread, with the time base plus the sign-extended decrementer as the deadline. | [OFW-4.93 lv1 a:0x2C6110-0x2C613C] |
| lv1 arms the timer only while the pause flag and the wake flag are both set. | [OFW-4.93 lv1 a:0x2C6264-0x2C629C] |
| When the timer fires with the pause flag set, lv1 takes the PPE lock, sets the byte at +1830, clears the pause flag and runs the wake list. | [OFW-4.93 lv1 a:0x2C5CC8-0x2C5D3C] |
| The `pause` handler sets r31 to 0 before it calls the pause step. | [OFW-4.93 lv1 a:0x2EB6F8] |
| The `pause` handler returns r31 as r3. | [OFW-4.93 lv1 a:0x2EB76C] |
| On the return, with the byte at +1830 set, lv1 clears the byte and writes DEC = 0. | [OFW-4.93 lv1 a:0x2C425C-0x2C4274] |
| lv1's common interrupt work holds a setter of the byte at +1830. | [OFW-4.93 lv1 a:0x2C6374] |
| A suspended PPE thread resumes on a decrementer interrupt when TSCR enables that wake for the thread. | [CBE-Handbook p:321 s:10.8.2.1] |

## The vector by firmware

| Fact | Citation |
| --- | --- |
| The 3.15, 3.41, 3.70 and 4.93 images hold the same entry block of the vector. | [OFW-3.15 lv1 a:0x0c00-0x0c58] [OFW-3.41 lv1 a:0x0c00-0x0c58] [OFW-3.70 lv1 a:0x0c00-0x0c58] [OFW-4.93 lv1 a:0x0c00-0x0c58] |
| The 1.94 entry block differs from that block only in the targets of its branches. | [OFW-1.94 lv1 a:0x0c20] [OFW-1.94 lv1 a:0x0c40] |
| The 1.50 entry block also reads the table's count and base at other offsets from HSPRG0. | [OFW-1.50 lv1 a:0x0c24-0x0c30] |
| The 3.15 dispatch block loads the TOC address 0x350470 into r2. | [OFW-3.15 lv1 a:0x0fa4-0x0fac] |
| The 3.41 dispatch block loads the TOC address 0x34E0E0 into r2. | [OFW-3.41 lv1 a:0x0fa4-0x0fac] |
| The 3.70 dispatch block loads the TOC address 0x35A548 into r2. | [OFW-3.70 lv1 a:0x0fa4-0x0fac] |
| The 4.93 dispatch block loads the TOC address 0x35A038 into r2. | [OFW-4.93 lv1 a:0x0fa4-0x0fac] |

## The past-the-table status

| Fact | Citation |
| --- | --- |
| The `sc` vector reads the table's entry count and base from HSPRG0. | [OFW-4.93 lv1 a:0x0c24] [OFW-4.93 lv1 a:0x0c30] |
| The vector compares the number in r11 with the entry count (`cmpld r11, r0`). | [OFW-4.93 lv1 a:0x0c34] |
| For a number that is not less than the count, the vector runs `li r3, -20`. | [OFW-4.93 lv1 a:0x0c44] |
| The vector then runs `clrldi r3, r3, 32`, then `rfid`. | [OFW-4.93 lv1 a:0x0c50] |
| The 1.50, 1.94, 3.15, 3.41 and 3.70 images hold the same instructions. | [OFW-1.50 lv1 a:0x0c34-0x0c50] [OFW-1.94 lv1 a:0x0c34-0x0c50] [OFW-3.15 lv1 a:0x0c34-0x0c50] [OFW-3.41 lv1 a:0x0c34-0x0c50] [OFW-3.70 lv1 a:0x0c34-0x0c50] |

## The problem-state refusal

| Fact | Citation |
| --- | --- |
| The vector reads SRR1 (`mfspr r12, 27`). | [OFW-4.93 lv1 a:0x0f64] |
| The vector extracts `MSR[PR]`, SRR1 bit 49 (`rldicl r12, r12, 50, 63`). | [OFW-4.93 lv1 a:0x0f90] |
| For a caller in problem state and a table entry whose low bit is clear, the vector runs `li r3, -3`. | [OFW-4.93 lv1 a:0x1088] |
| The vector then runs `clrldi r3, r3, 32`. | [OFW-4.93 lv1 a:0x108c] |
| The 3.15, 3.41 and 3.70 images hold these instructions at the same addresses. | [OFW-3.15 lv1 a:0x0f64-0x108c] [OFW-3.41 lv1 a:0x0f64-0x108c] [OFW-3.70 lv1 a:0x0f64-0x108c] |
| The 1.50 dispatch is at 0x09b0. | [OFW-1.50 lv1 a:0x09b0] |
| The 1.50 SRR1 read is at 0x09b4. | [OFW-1.50 lv1 a:0x09b4] |
| The 1.50 `MSR[PR]` extract is at 0x09e0. | [OFW-1.50 lv1 a:0x09e0] |
| The 1.50 status is at 0x0ad0. | [OFW-1.50 lv1 a:0x0ad0] |
| The 1.94 block holds these instructions at the 1.50 addresses. | [OFW-1.94 lv1 a:0x09b0-0x0ad0] |

## The caller's TSRL

| Fact | Citation |
| --- | --- |
| The vector saves SPR 896 at entry. | [OFW-4.93 lv1 a:0x0c0c-0x0c10] |
| The past-the-table return loads the saved value into r0 and writes it back to SPR 896. | [OFW-4.93 lv1 a:0x0c48-0x0c54] |
| The return through `hrfid` loads the saved value into r0 and writes it back to SPR 896. | [OFW-4.93 lv1 a:0x1054-0x1078] |

## The CR7 of the hrfid return

| Fact | Citation |
| --- | --- |
| The return through `hrfid` calls a function with r3 = 1. | [OFW-4.93 lv1 a:0x1020-0x1024] |
| Each path through that function ends with a compare of a positive value with 0 in CR7. | [OFW-4.93 lv1 a:0x1240-0x132c] |
| The 3.15, 3.41 and 3.70 returns hold the same instructions at the same addresses, except the TOC address that each loads into r2. | [OFW-3.15 lv1 a:0x0f60-0x107c] [OFW-3.41 lv1 a:0x0f60-0x107c] [OFW-3.70 lv1 a:0x0f60-0x107c] |
| The 3.15, 3.41 and 3.70 functions hold the same instructions at the same addresses. | [OFW-3.15 lv1 a:0x1240-0x132c] [OFW-3.41 lv1 a:0x1240-0x132c] [OFW-3.70 lv1 a:0x1240-0x132c] |
| The 1.50 and 1.94 returns hold the other compares of the 4.93 return, and no call of the function. | [OFW-1.50 lv1 a:0x09b0-0x0ac4] [OFW-1.94 lv1 a:0x09b0-0x0ac4] |

## The LR of the hrfid return

| Fact | Citation |
| --- | --- |
| The `bnel` at this address writes LR, and no later instruction of the return writes it. | [OFW-4.93 lv1 a:0x1050] |
| The 3.15, 3.41 and 3.70 returns hold the same `bnel`. | [OFW-3.15 lv1 a:0x1050] [OFW-3.41 lv1 a:0x1050] [OFW-3.70 lv1 a:0x1050] |
| The reference console shows `HRFID_LR` in LR after each call that returns through `hrfid`. | `lv1_sc_return_registers` |
| Each image of `HRFID_EARLY_LR_FIRMWARE` holds the `bnel` at 0x0A98 and the `hrfid` at 0x0AC4, and no instruction between them writes LR. | [OFW-1.02 lv1 a:0x0A98-0x0AC4] [OFW-1.10 lv1 a:0x0A98-0x0AC4] [OFW-1.11 lv1 a:0x0A98-0x0AC4] [OFW-1.30 lv1 a:0x0A98-0x0AC4] [OFW-1.31 lv1 a:0x0A98-0x0AC4] [OFW-1.32 lv1 a:0x0A98-0x0AC4] [OFW-1.50 lv1 a:0x0A98-0x0AC4] [OFW-1.51 lv1 a:0x0A98-0x0AC4] [OFW-1.54 lv1 a:0x0A98-0x0AC4] [OFW-1.60 lv1 a:0x0A98-0x0AC4] [OFW-1.70 lv1 a:0x0A98-0x0AC4] [OFW-1.80 lv1 a:0x0A98-0x0AC4] [OFW-1.81 lv1 a:0x0A98-0x0AC4] [OFW-1.82 lv1 a:0x0A98-0x0AC4] [OFW-1.90 lv1 a:0x0A98-0x0AC4] [OFW-1.92 lv1 a:0x0A98-0x0AC4] [OFW-1.93 lv1 a:0x0A98-0x0AC4] [OFW-1.94 lv1 a:0x0A98-0x0AC4] [OFW-2.00 lv1 a:0x0A98-0x0AC4] [OFW-2.01 lv1 a:0x0A98-0x0AC4] [OFW-2.10 lv1 a:0x0A98-0x0AC4] [OFW-2.17 lv1 a:0x0A98-0x0AC4] |
| From 2.20 on, the return's last `bnel` is at 0x1050. | [OFW-2.20 lv1 a:0x1050] |

## The hypercall table sites

| Fact | Citation |
| --- | --- |
| At 1.94, `set_lv1_hvcall_table` loads the table base from the doubleword at TOC - 0x1540. | [OFW-1.94 lv1 a:0x2D8DEC] |
| That doubleword holds the 1.94 `table_base` of `HYPERCALL_TABLE_SITES`. | [OFW-1.94 lv1 a:0x38CDB0-0x38CDB4] |
| The 1.94 vector loads the TOC address 0x38E2F0. | [OFW-1.94 lv1 a:0x09f4-0x09fc] |

## The CTR of the service thunk

| Fact | Citation |
| --- | --- |
| The service thunk calls the number's service through CTR. | [OFW-4.93 lv1 a:0x2C8AA8-0x2C8AAC] |
| The thunk then copies seven reply words in a loop that counts CTR down to 0. | [OFW-4.93 lv1 a:0x2C8B14-0x2C8B34] |
| The thunk skips the loop for a number with no service. | [OFW-4.93 lv1 a:0x2C89F4-0x2C8A04] |
