# The PPE core

The facts of the PPE core that CellGov models: the time base, the
processor version, the reservation and cache granules, the VSCR, the
user MSR, the SPR privilege classes, the page table match, the
floating-point results, the machine check and some instruction
encodings. They come from
the PowerPC books, the CBEA, the CBE handbook and the AltiVec PEM, and
from captures of the reference console. The items that point here are
in `cellgov_ps3_abi::hw::ppu`, `cellgov_ps3_abi::hw::ppu_supervisor`,
`cellgov_ps3_abi::hw::ppu_mmu`, `cellgov_ps3_abi::hw::ppu_spr` and
`cellgov_ps3_abi::hw::ppc_isa`, in the kernel run and the guest
argument block of `cellgov_boot`, and in the decoder, the state, the
floating-point arms, the `exec::fault` module and the `supervisor`
module of `cellgov_ppu`.
[../README.md](../README.md) gives the form of a page.

## `CELL_PPU_TIMEBASE_HZ`

| Fact | Citation |
| --- | --- |
| The reference console's `sys_time_get_timebase_frequency` returns `CELL_PPU_TIMEBASE_HZ`. | `lv2_timer_time_tty` |
| A one-second `sys_timer_sleep` on the reference console takes 79,802,891 time base ticks. | `lv2_timer_time_tty` |

## `PPU_TIME_BASE_ORIGIN`

| Fact | Citation |
| --- | --- |
| The reference console's time base counts from power-on. | `ppu_timebase_reads` |
| A title's first read of the time base on the reference console holds more than ten hours of ticks. | `ppu_timebase_reads` |

## `CELL_BP_VR`

| Fact | Citation |
| --- | --- |
| The 4.93 kernel stores the word that its boot `mfspr` of BP_VR reads at offset 0xb8 of its boot repository record. | the README of `lv2_repository_boot_nodes` |
| The console capture reads `CELL_BP_VR` at offset 0xb8 of that record. | `lv2_repository_boot_nodes` |

## `RESERVATION_LINE_BYTES`

| Fact | Citation |
| --- | --- |
| On the reference console, another thread's store 64 bytes past the start of a reserved line breaks the reservation in each of 32 trials. | `ppu_granule_nan` |
| On the reference console, another thread's store 128 bytes past the start of a reserved line breaks the reservation in none of 32 trials. | `ppu_granule_nan` |

## `DCBZ_BLOCK_BYTES`

| Fact | Citation |
| --- | --- |
| On the reference console, one `dcbz` 40 bytes into a 128-byte-aligned block zeroes exactly the 128 bytes of that block. | `ppu_granule_nan` |

## `VSCR_DEFINED_BITS`

| Fact | Citation |
| --- | --- |
| After a write of all ones to the VSCR, the reference console reads every reserved bit as 0. | `ppu_vscr_sat` |
| After a write of 0xA5A5A5A5 to the VSCR, the reference console reads every reserved bit as 0. | `ppu_vscr_sat` |

## `UserMsr`

| Fact | Citation |
| --- | --- |
| On the main thread and on a created thread, `addic` of 0xFFFF_FFFF + 1 leaves CA clear. | `ppu_user_msr` |
| On the main thread and on a created thread, an `add.` with the result 0x8000_0000 sets CR0 GT. | `ppu_user_msr` |
| With FPSCR VE = 1, an `fdiv` of 0 / 0 on either thread sets FEX. | `ppu_user_msr` |
| With FPSCR VE = 1, an `fdiv` of 0 / 0 on either thread leaves its target unchanged. | `ppu_user_msr` |
| With FPSCR VE = 1, the thread continues after an `fdiv` of 0 / 0. | `ppu_user_msr` |

## `GAME_THREAD_MSR`

| Fact | Citation |
| --- | --- |
| On a CECH-2001A at 4.93 CEX, lv1 answers a problem-state `sc` with LEV = 1 through `hrfid` and returns `GAME_THREAD_MSR` in r12. | `lv1_sc_return_registers` |
| lv1 returns that r12 for each number in the hypercall table. | `lv1_sc_return_registers` |
| A number past the hypercall table returns through `rfid` with the table base in r12. | `lv1_sc_return_registers` |
| On a CECH-2001A at 4.93 CEX, r12 holds `MSR_FP` after the thread uses the FP unit, and `MSR_VXU` after it uses the vector unit. | `lv1_sc_unit_use` |
| r12 holds neither `MSR_FP` nor `MSR_VXU` after the thread wakes from `sys_timer_usleep`. | `lv1_sc_unit_use` |

## `PPE_PTE_AVPN`

| Fact | Citation |
| --- | --- |
| The PPE does not implement PTE bits 0:15 and matches as if they were 0. | [CBE-Handbook p:88 s:4.2.6.5] |
| PTE bits 0:14 are reserved and bits 15:56 are the AVPN. | [CBE-Handbook p:86 s:4.2.6.2] |
| The SLB does not implement VSID bits 0:14, and keeps VSID bit 15. | [CBE-Handbook p:84 s:4.2.5.2] |
| A match compares AVPN bits 0:51 with VA bits 0:51 and, for p < 28, AVPN bits 52:51+q with VA bits 52:51+q, where q = min(5, 28-p). | [PPC-Book3 p:38 s:4.5.3] |
| Pages 88 and 86 of the CBE handbook disagree on PTE bit 15. | [CBE-Handbook p:88 s:4.2.6.5] [CBE-Handbook p:86 s:4.2.6.2] |
| Under each of the two pages, a VA with bit 15 = 1 does not match a PTE with bit 15 = 0. | [CBE-Handbook p:88 s:4.2.6.5] [CBE-Handbook p:86 s:4.2.6.2] |

## `PPU_SPR_MAP`

| Fact | Citation |
| --- | --- |
| Figure 17 lists the mtspr encodings. | [PPC-Book3 p:19 s:3.4.2] |
| An mtspr is privileged when spr0 = 1. | [PPC-Book3 p:19 s:3.4.2] |
| An optional SPR that the implementation lacks is as if Figure 17 did not list it. | [PPC-Book3 p:19 s:3.4.2] |
| Figure 17 marks "hypv" the SPRs that only hypervisor state can write. | [PPC-Book3 p:19 s:3.4.2] |
| In supervisor state, an mtspr of a "hypv" SPR has no effect or takes a privileged-instruction interrupt. | [PPC-Book3 p:19 s:3.4.2] |
| Figure 18 lists the mfspr encodings. | [PPC-Book3 p:21 s:3.4.2] |
| An mfspr is privileged when spr0 = 1. | [PPC-Book3 p:21 s:3.4.2] |
| Every SPR number that Figure 18 does not list is reserved. | [PPC-Book3 p:21 s:3.4.2] |
| Figure 18 marks HSPRG0, HSPRG1, RMOR, HRMOR, HSRR0, HSRR1, LPCR and LPIDR "hypv" for mfspr. | [PPC-Book3 p:21 s:3.4.2] |
| Figure 18 marks SDR1, PURR, HDEC, DABR and DABRX privileged for mfspr. | [PPC-Book3 p:21 s:3.4.2] |
| The PPE takes a privileged-instruction interrupt for a problem-state or supervisor-state access to a hypervisor SPR. | [CBE-Handbook p:254 s:9.5.9] |
| The PPE takes a privileged-instruction interrupt for a problem-state access to a privileged SPR. | [CBE-Handbook p:254 s:9.5.9] |
| The PPE takes an illegal-instruction interrupt for an access to a reserved SPR. | [CBE-Handbook p:254 s:9.5.9] |
| Only the hypervisor can read the TLB. | [CBE-Handbook p:98 s:4.2.7.8] |
| Only the hypervisor can access the TLB facilities. | [CBE-Handbook p:332 s:11.2.3] |
| Supervisor-state software controls the L2 and TLB replacement through the RMTs. | [CBE-Handbook p:152 s:6.3] |
| The privileged mtspr and mfspr access the address range registers. | [CBE-Handbook p:153 s:6.3.1.3] |
| mftb names the time base as TBR 268 and its upper half as TBR 269. | [PPC-Book2 p:30 s:4.1] |
| Figure 18, the v2.02 mfspr figure, does not list TBR 268 or TBR 269. | [PPC-Book2 p:30 s:4.1] [PPC-Book3 p:21 s:3.4.2] |
| The reference console runs mfspr 268 in problem state and reads the time base. | `ppu_may_trap_mfspr268` |
| The reference console runs mfspr 269 in problem state and reads the time base. | `ppu_may_trap_mfspr269` |
| VRSAVE is SPR 256, a user register. | [AltiVec-PEM p:2-6 s:2.3.3] |
| Table C-1 places the CBEA PPE SPRs: BP_VR, the RMT, range and class-ID registers. | [CBEA p:303 s:Appendix C] |
| Table C-1 places the TLB management SPRs. | [CBEA p:304 s:Appendix C] |
| A problem-state access to an inaccessible SPR takes a privileged or an illegal interrupt by the high-order bit of the SPR number. | [CBEA p:312 s:Appendix E] |
| E.4 names reads of write-only SPRs among the inaccessible accesses. | [CBEA p:313 s:Appendix E] |
| The PPU signal-selection table gives SPR address 1009 for HID1. | [CBE-Handbook p:789 s:C.2.1] |
| Implementation-specific registers such as the HID registers are hypervisor resources. | [PPC-Book3 p:7 s:1.7.5] |
| Book III names the PIR a hypervisor resource. | [PPC-Book3 p:7 s:1.7.5] |
| The available documents give no SPR number for HID0, HID4 to HID6, TSCR, TTR and the other PPE implementation registers. | a search of the PowerPC books, the CBEA and the CBE handbook for their SPR numbers |

## `PS3_PROCESS_CTRL`

| Fact | Citation |
| --- | --- |
| Three concurrent threads of one process read all four combinations of CTRL CT and TE. | `ppu_ctrl_threads` |

## `ENABLED_THREADS`

| Fact | Citation |
| --- | --- |
| The PPE ignores a write of the CTRL TE bits outside hypervisor state. | [CBE-Handbook p:321 s:10.8.1] |
| On the reference console, hardware thread 1 runs kernel code during the boot. | `lv2_record_port_ids` |

## `kernel_partition`

| Fact | Citation |
| --- | --- |
| When lv1 switches a thread to the PPE, it loads LPCR from the thread's lv1 context and RMOR from the PPE object. | [OFW-4.93 lv1 a:0x2C47A0-0x2C47AC] |
| When lv1 switches a thread to the PPE, it loads SDR1 from the page table of the PPE's address space. | [OFW-4.93 lv1 a:0x2C47BC-0x2C47D0] |

## The initial stack frame

| Fact | Citation |
| --- | --- |
| The PPE 64-bit initial stack frame holds an argument-pointer array and an environment-pointer array, each closed by a NULL pointer. | [CBE-Handbook p:397 s:14.3] |
| The two pointer arrays sit below an information block that holds the strings that they point into. | [CBE-Handbook p:397 s:14.3] |
| Figure 14-2 shows a padding of unspecified, variable size below the information block. | [CBE-Handbook p:397 s:14.3] |
| R4 names the argument array and R5 the environment array. | [CBE-Handbook p:397 s:14.3] |
| Table 14-7 assigns R6 the auxiliary-vector pointer and requires that vector to hold at least an AT_NULL entry. | [CBE-Handbook p:396 s:14.3.1.2] |
| R4 points at a NULL pointer when there are no arguments, and R5 points at one when there is no environment. | [CBE-Handbook p:396 s:14.3.1.2] |

## Floating point

| Fact | Citation |
| --- | --- |
| On the reference console, `fadd` and `fmadd` on an SNaN return it with `PPC_F64_QUIET_BIT` set and its sign and payload kept. | `ppu_granule_nan` |
| Under the process's default FPSCR, the reference console returns `PPC_GENERATED_QNAN_F64` for these double-precision operations: `0/0`, `inf/inf`, `inf-inf`, `inf+-inf`, `0*inf`, the square root of -1 and `inf*0+1`. | `ppu_granule_nan` |
| Under the process's default FPSCR, the reference console returns `PPC_GENERATED_QNAN_F64` for these single-precision operations: `0/0`, `inf+-inf` and the square root of -1. | `ppu_granule_nan` |
| The reference console's `mffs` writes `PPE_MFFS_HIGH_WORD` with the FPSCR 0 and with the FPSCR 0x8000_0003. | `ppu_fpscr_moves` `ppu_fpscr_settle` |
| `mffs` reads FPSCR bits 20 and 29 as 0 after `mtfsf`, `mtfsfi` or `mtfsb1` writes them. | `ppu_fpscr_ni_write` |
| With NI written 1, the reference console gives IEEE results. | `ppu_reference_vectors` |
| With an exception enable bit set, the reference console runs each enabled case of the floating-point instructions to completion. | `ppu_fp_enabled_results` |
| The reference console runs to completion after an FPSCR move that sets an exception bit and its enable bit together. | `ppu_fpscr_enabled_moves` |

## `sc`

| Fact | Citation |
| --- | --- |
| `sc` holds LEV in instruction bits 20:26, bits 5:11 counted from the least significant bit. | [PPC-Book1 p:26 s:2.4.2 System Call Instruction] |
| LEV values above 1 are reserved. | [PPC-Book3 p:12 s:2.3.1] |
| Bits 0:5 of the LEV field are a reserved field. | [PPC-Book3 p:12 s:2.3.1] |
| The processor ignores a reserved field. | [PPC-Book1 p:3 s:1.5.2] |
| Bit 30 of `sc` is 1, and bit 31 is a reserved field. | [PPC-Book1 p:8 s:1.7.3 SC-Form] |

## `lq`

| Fact | Citation |
| --- | --- |
| `lq` is a privileged DQ-form instruction, and RT = RA is an invalid form. | [PPC-Book3 p:92 s:8.4] |
| On the reference console, an `lq` in problem state ends the process. | `ppu_may_trap_lq` |
| On the reference console, an `lq` with RT = RA in problem state ends the process. | `ppu_may_trap_lq_rt_ra` |

## The unaligned vector accesses

| Fact | Citation |
| --- | --- |
| Table A-9 lists `lvlx` and `stvlx` as the VXU load and store left and `lvrx` and `stvrx` as the VXU load and store right, each with an `l` form. | [CBE-Handbook p:744 s:A.3.3] |
| On the reference console, the primary-31 words with the extended opcodes 583, 711, 839 and 967 end the process. | `ppu_may_trap_vxo583` `ppu_may_trap_vxo711` `ppu_may_trap_vxo839` `ppu_may_trap_vxo967` |

## `PpuInterrupt::MachineCheck`

| Fact | Citation |
| --- | --- |
| lv1 sets HID0 with en_prec_mchk = 0. | [OFW-4.93 lv1 a:0x2C7664-0x2C766C] |
| HID0 bit 26 is en_prec_mchk. | [CBE-Handbook p:305 s:10.4.2] |
| With HID0\[en_prec_mchk\] = 0, both threads take the machine check, it is not recoverable, and the thread that issued the load sees it as instruction-caused. | [CBE-Handbook p:248 s:9.5.2] |
