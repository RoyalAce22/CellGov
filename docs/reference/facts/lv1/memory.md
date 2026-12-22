# The memory hypercalls

The facts of the memory hypercalls of `cellgov_lv1`: the virtual
address spaces, the page tables, the memory regions, the region
allocator, the page table invalidation, the pages of the MMIO mappings
and the storage of the allocated regions. They come from the decrypted
4.93 `lv1.self`, read with `cellgov dev disasm`. The facts of the MMIO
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
