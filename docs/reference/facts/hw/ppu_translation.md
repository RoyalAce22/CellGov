# The PPE address translation

The facts of PPE address translation that the translating thread of
`cellgov_ppu` rests on: the order of the storage interrupts that
translation and caching-inhibited storage raise, storage protection,
the reference and change bits that a table lookup writes, the cache
management instructions, aliases, and the hypervisor real modes that
the model leaves out. They come from the PowerPC books and from the
Cell Broadband Engine Programming Handbook. The items that point here
are in the `unit::translation` and `mmu` modules of `cellgov_ppu`. The
page table entry match is on [ppu.md](ppu.md), section `PPE_PTE_AVPN`.
[../README.md](../README.md) gives the form of a page.

## Storage interrupt order

| Fact | Citation |
| --- | --- |
| The PPE takes the alignment interrupt when it cannot perform the data access in caching-inhibited storage. | [CBE-Handbook p:253 s:9.5.8] |
| The data segment interrupt and the page-fault data storage interrupt outrank the alignment interrupt of caching-inhibited storage. | [CBE-Handbook p:290 s:9.10] |
| A store's alignment interrupt in caching-inhibited storage follows the page-protection data storage interrupt when C is 0, and precedes it when C is 1, with no condition on PP. | [CBE-Handbook p:290 s:9.10] |
| A fixed-point load's alignment interrupt in caching-inhibited storage precedes the page-protection data storage interrupt, with no condition on C. | [CBE-Handbook p:290 s:9.10] |
| A word-aligned double-precision floating-point load that is not doubleword-aligned takes its alignment interrupt in caching-inhibited storage before the page-protection data storage interrupt. | [CBE-Handbook p:290 s:9.10] |
| Footnote 4: a misaligned caching-inhibited store is speculative, and takes its alignment interrupt before its table lookup is performed. | [CBE-Handbook p:90 s:4.2.6.8] |

## Storage protection

| Fact | Citation |
| --- | --- |
| Figure 30 permits a store only on a read/write entry: with key 1, PP 00 and PP 11 both refuse a store. | [PPC-Book3 p:45 s:4.10.1] |
| A data storage interrupt of a store sets DAR in the first doubleword, in address order, that the store attempted in the page that caused the interrupt. | [PPC-Book3 p:67 s:5.5.3] |

## Reference and change bits

| Fact | Citation |
| --- | --- |
| A table lookup that matches an entry with R = 0 sets R, whatever storage interrupt the access takes. | [CBE-Handbook p:90 s:4.2.6.8] |
| A store's table lookup sets C from 0 to 1 unless the access takes a storage exception. | [CBE-Handbook p:90 s:4.2.6.8] |
| The PPE performs all stores in order, its page table entry updates included. | [CBE-Handbook p:90 s:4.2.6.8] |
| The pieces of an operand that crosses a page boundary are separate accesses for R and C. | [PPC-Book3 p:43 s:4.9] |
| C may be set for a permitted store that is not performed. | [PPC-Book3 p:43 s:4.9] |
| Figure 29 lets an in-order store that is not performed set C. | [PPC-Book3 p:44 s:4.9] |
| A storage exception is one that causes, among others, a Data Storage, a Data Segment or an Alignment interrupt. | [PPC-Book3 p:26 s:4.2.1] |

## Cache management instructions

| Fact | Citation |
| --- | --- |
| A cache management instruction is treated as a load only for translation, program order, protection, R and C recording, and access ordering. | [PPC-Book2 p:18 s:3.2] |
| `dcbst` writes the modified locations of the block from the data cache to main storage. | [PPC-Book2 p:21 s:3.2.2] |

## Aliases

| Fact | Citation |
| --- | --- |
| Two effective addresses of one storage location are aliases of it. | [PPC-Book2 p:7 s:1.7] |
| An access through one alias invalidates and reloads a data cache line held under the other alias. | [CBE-Handbook p:138 s:6.1.3.10] |

## `HYPERVISOR_REAL_MODE`

| Fact | Citation |
| --- | --- |
| The Real Mode Storage Control facility marks storage as non-Guarded only in hypervisor real addressing mode. | [PPC-Book3 p:90 s:8.2] |
| With MSR\[HV\] = 1, the HRMOR offsets an access with EA bit 0 = 0, and an access with EA bit 0 = 1 uses EA bits 2:63 as the real address. | [PPC-Book3 p:29 s:4.2.6] |
| Table 4-8: the PPE's hypervisor offset mode ORs the HRMOR into the EA, and its hypervisor real mode uses EA bits 22:63 as the real address. | [CBE-Handbook p:99 s:4.2.8.1] |
