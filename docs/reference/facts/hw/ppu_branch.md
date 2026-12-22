# The PPE branches, modes and interrupts

The facts of the PPE branch, addressing-mode and interrupt rules that
the indirect-entry bound of `cellgov_ppu` rests on: the branch targets,
the CTR loops, real addressing mode, the MSR and the save-restore
registers on an interrupt, and the CTR on a hypercall return. They come
from the PowerPC books and from the 4.93 lv1 image. The items that
point here are in the `indirect_entry`, `hypercall_cfg` and
`caller_census` modules of `cellgov_ppu`.
[../README.md](../README.md) gives the form of a page.

## Branch target address

| Fact | Citation |
| --- | --- |
| In 32-bit mode a branch sets the high-order 32 bits of its target address to 0. | [PPC-Book1 p:20 s:2.4.1] |

## Branch on a decremented CTR

| Fact | Citation |
| --- | --- |
| BO 1a00t decrements CTR, then branches if CTR M:63 is not 0, with M = 0 in 64-bit mode and M = 32 in 32-bit mode. | [PPC-Book1 p:20 s:2.4.1] |

## CTR loop count

| Fact | Citation |
| --- | --- |
| `b` and `bc` reach CIA + EXTS(displacement), or EXTS(displacement) when AA = 1. | [PPC-Book1 p:24 s:2.4] |
| `mtlr` and `mtctr` copy RS into LR or CTR. | [PPC-Book1 p:81 s:3.3.13] |
| `addi` and `addis` add EXTS(SI) or EXTS(SI \|\| 0x0000) to RA, or to 0 when RA is 0. | [PPC-Book1 p:51 s:3.3.8] |

## Real addressing mode

| Fact | Citation |
| --- | --- |
| Real addressing mode ignores EA bit 1, and with MSR\[HV\] = 0 and LPES1 = 1 the offset real mode mechanism controls the access. | [PPC-Book3 p:29 s:4.2.6] |

## MSR bits on an interrupt

| Fact | Citation |
| --- | --- |
| Figure 35: each interrupt sets MSR\[IR\] to 0, and sets MSR\[PR\] to 0. | [PPC-Book3 p:65 s:5.5] |
| Each interrupt sets MSR\[SF\] to 1. | [PPC-Book3 p:65 s:5.5] |
| `rfid` places the OR of SRR1 bits 0 and 1 into MSR\[SF\], and SRR1 bit 1 into MSR bit 1. | [PPC-Book3 p:13 s:2.3] |

## Interrupts and the save-restore registers

| Fact | Citation |
| --- | --- |
| A System Call interrupt sets SRR0 and SRR1 only; it leaves HSRR0 and HSRR1 unchanged. | [PPC-Book3 p:73 s:5.5.13] |
| A Decrementer interrupt occurs with MSR\[EE\] = 1 and sets SRR0 and SRR1. | [PPC-Book3 p:72 s:5.5.11] |
| A Hypervisor Decrementer interrupt sets HSRR0 and HSRR1. | [PPC-Book3 p:72 s:5.5.12] [PPC-Book3 p:73 s:5.5.12] |

## DAR on a storage interrupt

| Fact | Citation |
| --- | --- |
| A Data Storage interrupt sets DAR to the effective address of the storage element. | [PPC-Book3 p:67 s:5.5.3] |
| An Alignment interrupt sets DAR to the effective address that the instruction computed. | [PPC-Book3 p:70 s:5.5.8] |

## Hypercall return and CTR

| Fact | Citation |
| --- | --- |
| The special registers that `sc` alters depend on the system service. | [PPC-Book1 p:26 s:2.4.2] |
| `mtctr r1` puts the table entry in CTR before the handler runs. | [OFW-4.93 lv1 a:0x0F80] |

## Hypercall return and LR

| Fact | Citation |
| --- | --- |
| The return's last `bnel` writes LR = 0x1054. | [OFW-4.93 lv1 a:0x1050] |

## Offset real mode

| Fact | Citation |
| --- | --- |
| The offset real mode mechanism compares EA bits 2:63 with the RMLR limit and ORs them with the RMOR offset. | [PPC-Book3 p:30 s:4.2.6.2] |

## 32-bit mode addresses

| Fact | Citation |
| --- | --- |
| In 32-bit mode, the low-order 32 bits of the 64-bit result comprise the effective address, and the effective address arithmetic wraps from 2^32 - 1 to 0. | [PPC-Book1 p:15 s:1.12] |
| In 32-bit mode, a branch with LK = 1 places its effective address into LR with the high-order 32 bits at 0. | [PPC-Book1 p:15 s:1.12] |
| A change from 64-bit mode to 32-bit mode sets the high-order 32 bits of the next instruction address to 0. | [PPC-Book1 p:15 s:1.12] |

## Indirect branches and LR

| Fact | Citation |
| --- | --- |
| `bclr` reaches LR0:61 \|\| 0b00, and `bcctr` reaches CTR0:61 \|\| 0b00. | [PPC-Book1 p:25 s:2.4] |
| The registers that `bclr` and `bcctr` alter are CTR and LR. | [PPC-Book1 p:25 s:2.4] |
| `bclr` and `bcctr` with LK = 1 also set LR to CIA + 4. | [PPC-Book1 p:25 s:2.4] |
| A branch with LK = 1 sets LR to CIA + 4. | [PPC-Book1 p:24 s:2.4] |

## MSR on a mode switch

| Fact | Citation |
| --- | --- |
| `hrfid` places the OR of HSRR1 bits 0 and 1 into MSR\[SF\]. | [PPC-Book3 p:13 s:2.3] |
| An interrupt sets MSR bits IR and DR to 0 and MSR bit SF to 1. | [PPC-Book3 p:62 s:5.4] |
| `mtmsr` with L = 0 sets MSR\[IR\] from RS and does not alter the high-order 32 bits of the MSR. | [PPC-Book3 p:91 s:8.3] |
| `mtmsr` and `mtmsrd` with L = 0 are context synchronizing: the words that follow them are fetched and run in the context that they establish. | [PPC-Book3 p:4 s:1.6.1] |
