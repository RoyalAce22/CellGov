# The memory hypercalls

The facts of the memory hypercalls of `cellgov_lv1`: the virtual
address spaces, the page tables, the memory regions, the region
allocator, the page table invalidation, the pages of the MMIO mappings
and the storage of the allocated regions. They come from the decrypted
4.93 `lv1.self` and 4.93 LV2 kernel, read with `cellgov dev disasm`,
from captures of the reference console and from psdevwiki. The ABI
facts are in the `memory`, `page_table` and `address_space` modules of
`cellgov_ps3_abi::lv1`. The facts of the MMIO
memory region and of the allocator's counter are on
[device_bus.md](device_bus.md). One section covers one hypercall or one
handler path. [../README.md](../README.md) gives the form of a page.

## `write_htab_entry`

| Fact | Citation |
| --- | --- |
| The handler looks the page's logical partition address up in the partition's memory regions and maps the page in the region that holds it. | [OFW-4.93 lv1 a:0x2D2510] [OFW-4.93 lv1 a:0x2D30C4] |

## The duplicate search of write_htab_entry

| Fact | Citation |
| --- | --- |
| The search reads the group of the written slot, then the other group. | [OFW-4.93 lv1 a:0x2D2F24-0x2D2FC4] |
| The search loads only doubleword 0 of one entry at a time. | [OFW-4.93 lv1 a:0x2D2F48-0x2D2FC4] |
| The search skips the written slot. | [OFW-4.93 lv1 a:0x2D2F48-0x2D2FC4] |
| The search stops at the first duplicate. | [OFW-4.93 lv1 a:0x2D2F48-0x2D2FC4] |

## The region function

| Fact | Citation |
| --- | --- |
| The fixed path of the region function inserts a region at address 0. | [OFW-4.93 lv1 a:0x2CEC88-0x2CEC94] [OFW-4.93 lv1 a:0x2CED2C-0x2CED30] [OFW-4.93 lv1 a:0x2CEE3C-0x2CEE84] |
| The region function never gives an address that a region of the partition holds. | [OFW-4.93 lv1 a:0x2CEDE4-0x2CEDEC] |

## The region teardown

| Fact | Citation |
| --- | --- |
| The teardown of a logical SPE clears the region that a region map holds at the SPE's area and shadow addresses. | [OFW-4.93 lv1 a:0x2D06FC-0x2D0710] [OFW-4.93 lv1 a:0x2CF208-0x2CF234] |
| The map entry of each of those addresses stays after the teardown. | [OFW-4.93 lv1 a:0x2D06FC-0x2D0710] [OFW-4.93 lv1 a:0x2CF208-0x2CF234] |

## The page table of an address space

| Fact | Citation |
| --- | --- |
| A vas id of 0 names the address space of the PPE object that the calling thread's lv1 context names. | [OFW-4.93 lv1 a:0x2D1C90] |
| lv1 keeps the page table at the real address that the address space holds at +72 of its page table object. | [OFW-4.93 lv1 a:0x2D17E8] [OFW-4.93 lv1 a:0x2D2F40] |
| lv1 reads and writes the entries of the page table with translation off. | [OFW-4.93 lv1 a:0x2D17E8] [OFW-4.93 lv1 a:0x2D2F40] |
| The `read_htab_entries` and `write_htab_entry` handlers load the size exponent of the page table from +116 of the address space. | [OFW-4.93 lv1 a:0x2ECD98] [OFW-4.93 lv1 a:0x2ED478] |
| The two handlers divide 2 to the power of that exponent by `PTE_BYTES` for the entry count. | [OFW-4.93 lv1 a:0x2ECD98] [OFW-4.93 lv1 a:0x2ED478] |

## `read_htab_entries`

| Fact | Citation |
| --- | --- |
| The reader puts doubleword 0 of each entry in r4 to r7. | [OFW-4.93 lv1 a:0x2D1720] |
| For each entry, the reader shifts r8 left by 16 and ORs in the halfword at +14 of the entry. | [OFW-4.93 lv1 a:0x2D1800-0x2D1820] |

## The checks of write_htab_entry

| Fact | Citation |
| --- | --- |
| The handler rotates doubleword 1 twice under masks that keep the bits of `WRITE_HTAB_DOUBLEWORD1_RESERVED`, and refuses a nonzero result. | [OFW-4.93 lv1 a:0x2ED488-0x2ED494] |
| The handler counts the leading zeros of doubleword 0 with its low 7 bits cleared. | [OFW-4.93 lv1 a:0x2ED4A8-0x2ED4BC] |
| The handler refuses doubleword 0 when 79 less that count, as a signed word, is greater than or equal to the value of the function at 0x2B9CE8. | [OFW-4.93 lv1 a:0x2ED4A8-0x2ED4BC] |
| The function at 0x2B9CE8 returns 65. | [OFW-4.93 lv1 a:0x2B9CE8] |
| The large page worker starts at 0x2D368C. | [OFW-4.93 lv1 a:0x2D368C] |
| The worker returns the code 0x00DC817DB6321201 for a page size index that is not below the page size count of the address space. | [OFW-4.93 lv1 a:0x2D395C] |
| The handler gives `WRITE_HTAB_PAGE_SIZE_R3` for that code. | [OFW-4.93 lv1 a:0x2ED5B0] |
| The worker returns the code 0x00DC817DB6321202 for a large page whose address, less its large page bits, is not a multiple of the page size. | [OFW-4.93 lv1 a:0x2D393C] |
| The handler gives `WRITE_HTAB_ALIGNMENT_R3` for that code. | [OFW-4.93 lv1 a:0x2ED59C] |
| The writer at 0x2D2EC8 returns 4 for a duplicate entry. | [OFW-4.93 lv1 a:0x2D2EC8] |
| The handler gives `WRITE_HTAB_DUPLICATE_R3` for that 4. | [OFW-4.93 lv1 a:0x2ED53C] |

## `invalidate_htab_entries`

| Fact | Citation |
| --- | --- |
| For a nonzero r4, the handler compares 79 less the leading zero count of r4 with 65, the value of the function at 0x2B9CE8. | [OFW-4.93 lv1 a:0x2B9CE8] [OFW-4.93 lv1 a:0x2ED198-0x2ED1A8] |
| The worker takes the large page path for each r7 other than 12. | [OFW-4.93 lv1 a:0x2D1894] |

## The invalidate worker

| Fact | Citation |
| --- | --- |
| The worker searches the 8 entries of the primary group, then the 8 entries of the other group. | [OFW-4.93 lv1 a:0x2D1A24-0x2D1AB0] |
| The worker clears doubleword 0 of each entry that matches, and continues the search. | [OFW-4.93 lv1 a:0x2D1B80-0x2D1B90] |
| When the end of a page of the range wraps to address 0, the worker adds 1 to the high bits of the virtual address for the next page. | [OFW-4.93 lv1 a:0x2D1AB4-0x2D1AD4] |

## `map_htab`

| Fact | Citation |
| --- | --- |
| Hypercall 122 reaches lv1's memory call thunk, which calls the function that the memory call table holds for the number. | [OFW-4.93 lv1 a:0x2C89CC] |
| The function at 0x2C8B90 fills the memory call table at run time. | [OFW-4.93 lv1 a:0x2C8B90] |
| The stub at 0x2DDF8C passes that function the 2-entry array at 0x362258. | [OFW-4.93 lv1 a:0x2DDF8C] [OFW-4.93 lv1 a:0x362258] |
| The array gives hypercall 122 the descriptor 0x347A48, which names the worker at 0x2DDB20. | [OFW-4.93 lv1 a:0x347A48] [OFW-4.93 lv1 a:0x2DDB20] |
| The worker takes the vas id in r3 and gives `HTAB_NO_ENTRY_R3` when it finds no address space. | [OFW-4.93 lv1 a:0x2DDC90] |
| The worker makes a memory region over the page table, puts its address in r4 and gives r3 0. | [OFW-4.93 lv1 a:0x2DDD94-0x2DDE38] |
| The region's logical partition address encodes the size exponent of the page table and takes the value of the partition's region counter. | [OFW-4.93 lv1 a:0x2CEC78] |
| `allocate_memory` takes its addresses from the same counter. | [OFW-4.93 lv1 a:0x2DEA94] |

## The selection of an address space

| Fact | Citation |
| --- | --- |
| A selection of an address space stores its page table object at +56 of the PPE object. | [OFW-4.93 lv1 a:0x2C51BC] |
| The selection then calls the function at 0x2C37E0. | [OFW-4.93 lv1 a:0x2C37E0] [OFW-4.93 lv1 a:0x2C51E4] |
| That function loads SDR1 with the address at +72 of the page table object, ORed with the exponent at +100 less `HTAB_SIZE_EXP_MIN`. | [OFW-4.93 lv1 a:0x2C3A40-0x2C3A54] |

## The steps of the region function

| Fact | Citation |
| --- | --- |
| The region function starts at 0x2CEC78. | [OFW-4.93 lv1 a:0x2CEC78] |
| The function refuses a size above `REGION_SIZE_MAX`. | [OFW-4.93 lv1 a:0x2CECC8-0x2CECD4] |
| The function computes the count of counter values that the address holds, 2^(42 - e), and the mask below it. | [OFW-4.93 lv1 a:0x2CED50-0x2CED58] [OFW-4.93 lv1 a:0x2CED74] |
| The function ANDs the counter value with the mask, shifts it left by `e` and ORs in `e << 42`. | [OFW-4.93 lv1 a:0x2CED98-0x2CEDA8] |
| The function inserts the address in the partition's set of region addresses. | [OFW-4.93 lv1 a:0x2CEDCC] |
| The insert gives the status 4 when the set holds an equal address. | [OFW-4.93 lv1 a:0x2CEA0C-0x2CEA20] [OFW-4.93 lv1 a:0x2CEA7C] |
| On the status 4, the function takes the next counter value and makes the address again. | [OFW-4.93 lv1 a:0x2CEDE4-0x2CEDEC] |
| The function counts its attempts. | [OFW-4.93 lv1 a:0x2CEDC8] |
| After 2^(42 - e) attempts that each find a taken address, the function fails with no address. | [OFW-4.93 lv1 a:0x2CEDE8] [OFW-4.93 lv1 a:0x2CED80] [OFW-4.93 lv1 a:0x2CEE08-0x2CEE24] |

## The size exponent of a region

| Fact | Citation |
| --- | --- |
| The address of the GameOS region of 0xE900000 bytes at 0x700020000000 holds the exponent 28. | [PS3DEVWIKI-HV-RE s:GameOS_Physical_Memory_Regions] |
| The addresses of the 4.93 kernel's two boot allocations hold exponents that round their sizes up. | `BOOT_RECORD_CAPTURE` |

## The GameOS region counter at boot

| Fact | Citation |
| --- | --- |
| The address of the 4.93 kernel's first boot allocation holds the counter value of `GAME_OS_REGION_COUNTER_AT_BOOT`, and the second holds the next value. | `BOOT_RECORD_CAPTURE` |
| The 4.93 kernel's `sc` of `logical_console_construct`, of `get_logical_partition_id` and of `read_repository_node` are at these addresses. | [OFW-4.93 lv2_kernel a:0x800000000000FC54] [OFW-4.93 lv2_kernel a:0x800000000000CBFC] [OFW-4.93 lv2_kernel a:0x800000000000CE3C] |
| The 4.93 kernel makes only those three hypercalls before its first allocation. | a run of the 4.93 kernel from its entry to its first `allocate_memory` |

## The allocated memory region

| Fact | Citation |
| --- | --- |
| After its argument checks, the 4.93 `allocate_memory` worker keeps the size, the page size exponent and an array of page addresses in an 80-byte object. | [OFW-4.93 lv1 a:0x2DF05C-0x2DF0D4] |
| The worker gives each page of the region a page from lv1's page allocator. | [OFW-4.93 lv1 a:0x2DF0FC-0x2DF12C] |
| The page allocator fills the page with zeros. | [OFW-4.93 lv1 a:0x2C14F8-0x2C1508] |
| The region keeps the page size exponent at +160. | [OFW-4.93 lv1 a:0x2CF4F8] |
| The region's class is in the TOC slot at r2 - 8104. | [OFW-4.93 lv1 a:0x2DEAC4-0x2DEACC] [OFW-4.93 lv1 a:0x358090] |
| `write_htab_entry` calls the method at +24 of that class with the page's offset in the region. | [OFW-4.93 lv1 a:0x3621E8] [OFW-4.93 lv1 a:0x347BC8] |
| The method first checks that the region is live and is the caller's. | [OFW-4.93 lv1 a:0x2DDFC0-0x2DE000] [OFW-4.93 lv1 a:0x2DDE54-0x2DDE80] |
| The method then returns the code 0x997997D2B58E3C02 for a page shift above the exponent at +160. | [OFW-4.93 lv1 a:0x2DE008-0x2DE01C] [OFW-4.93 lv1 a:0x2DE080] |
| `write_htab_entry` gives `WRITE_HTAB_ALLOCATED_PAGE_SIZE_R3` for that code. | [OFW-4.93 lv1 a:0x2ED5C4-0x2ED5DC] [OFW-4.93 lv1 a:0x2ED60C-0x2ED618] |
| The method then gives the real address as the address of the page that holds the offset, plus the offset in that page. | [OFW-4.93 lv1 a:0x2DE020-0x2DE050] |
| The reference console's lv1 holds the cited code, slot, class entry and descriptor. | `lv1_allocated_page_translation` |

## `construct_virtual_address_space`

| Fact | Citation |
| --- | --- |
| The vector loads r4 to r10 from the return slots. | [OFW-4.93 lv1 a:0x1044-0x1068] |
| The constructor at 0x2D1FDC stores the size exponent of the page table at +116 of the new address space. | [OFW-4.93 lv1 a:0x2D1FDC] [OFW-4.93 lv1 a:0x2D2050] |
| The handler loads that exponent and shifts 1 left by it for r5. | [OFW-4.93 lv1 a:0x2EC6C0] |
| Between the check of the page size count and the check of the page shifts, the handler gives a count above 0x7FFFFFFF the r5 mark. | [OFW-4.93 lv1 a:0x2EC620] |

## The GameOS boot address space

| Fact | Citation |
| --- | --- |
| lv1 takes the vas id of an address space from the partition's object table. | [OFW-4.93 lv1 a:0x2CC6EC] |
| The 4.93 kernel's record of its virtual address space holds the vas id of `GAME_OS_BOOT_VAS_ID`. | `VAS_BOOT_RECORD_CAPTURE` |
