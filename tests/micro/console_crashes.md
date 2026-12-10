# Console crash ledger

A peek row names its space as `peek.lv1` or `peek.lv2` and its range as
`of 0x<first> to 0x<last>`. `console_crashes.tsv` lists the same ranges
in the same order, and the PS3 runner refuses a peek whose page
overlaps one. The runner refuses all console use while the two files
disagree.

| Call | Status | Evidence |
| --- | --- | --- |
| `sc 801` open `O_CREAT` under `/dev_flash` | suspected | a run of these three plus calls that ran clean elsewhere crashed |
| `sc 811` mkdir under `/dev_flash` | suspected | a run of these three plus calls that ran clean elsewhere crashed |
| mkdir 0777 / create 0666 under `/dev_hdd0/tmp` | suspected | a run of these three plus calls that ran clean elsewhere crashed |
| `sys_semaphore_create` until refused | suspected | crashed one run, sent with every call above |
| `sys_spu_image_open` on a PPU SELF | suspected | crashed one run, sent with every call above |
| raw SPU list put whose element is over 16 KB or misaligned (an MFC class 0 error with the class 0 mask at 0) | suspected | a raw SPU MFC edge run sent these, wrote its whole result, destroyed its three raw SPUs and then stopped answering until a power cycle; two of its raw SPUs ended with the MFC stopped on a class 0 DMA alignment error |
| `sysSpuRawGetIntStat` of class 1 | suspected | a raw SPU MFC edge run sent these, wrote its whole result, destroyed its three raw SPUs and then stopped answering until a power cycle; two of its raw SPUs ended with the MFC stopped on a class 0 DMA alignment error |
| `sysSpuRawDestroy` of a raw SPU whose MFC stopped on an error, then a second `sysSpuRawCreate` | suspected | a raw SPU MFC edge run sent these, wrote its whole result, destroyed its three raw SPUs and then stopped answering until a power cycle; two of its raw SPUs ended with the MFC stopped on a class 0 DMA alignment error |
| `_sys_prx_get_module_list` (494) with the pad word, `count` and every byte from 0x18 holding `0xAA` | confirmed | a module-list run whose only calls no clean run had sent were two of these (flags 2 and 0, size 0x20) never wrote its result and the console rebooted; flags 0 to 4 and sizes 0x20 and 0x28 with those words zero ran clean |
| RSX channel semaphore acquire (NV406E method 0x68) that stalls a live command stream, with PPU stores of a greater, a lesser and then the awaited value into the acquired label during the stall | suspected | on 2026-12-04 an RSX channel semaphore run brought its context up through libgcm and sent this acquire behind clean releases and reference writes. It then sent a read-write semaphore DMA select (handle 0x66606660), a release and a reference write, and exited within milliseconds. The run wrote its result file, the game unmount failed, and the console stopped answering. An earlier run of the same calls exited clean. In that run the read-write select came before the acquire, the channel executed no method after it, and so the acquire never stalled. The cause is not found |
| `_sys_prx_get_module_list` (494) with flags 2 and a null `pInfo` | confirmed | a module-list run whose only call no clean run had sent was this one stopped answering until a power cycle; the same run without it was clean |
| webMAN `peek.lv2` of 0x800000000F000000 to 0x800000000F03FFFF, the 4.93 kernel's window on its page table, all 0x40000 bytes that its virtual address space record gives | suspected | two of these reads reset their HTTP connections (a `runner_ps3 status` between them answered), the next request timed out and the console stopped; the kernel maps the window at boot with 64 KB pages, PP 0b11 and supervisor key 0, so a supervisor load there should not fault, and the cause is not found |
| webMAN `peek.lv2` of 0x80000000D0000000 to 0x80000000D00FFFFF, the 4.93 kernel's window on the logical SPE shadow pages | suspected | on 2026-11-11 `cellgov ps3 peek --host <console> --space lv2 --width 8 --address <nine words> --out <file>` read nine doublewords of the boot SPE's shadow page at 0x80000000D00FF000 (offsets 0xF00, 0x140, 0x148, 0x150, 0x610, 0x620, 0x800, 0xC00 and 0x0); the read reset its HTTP connection and the next `status` found the console down; the kernel maps each logical SPE's 4 KB shadow page at 0x80000000D0000000 + (resource id << 12), PP 0b11 (read only) and no-execute, so the window holds the shadow pages of resource ids 0 to 255 and the boot SPE's id 255 is its last page; lv1 backs each page with a zero-filled page of its own memory, a supervisor load there should not fault, and the cause is not found; both peek rows here read a PP 0b11 kernel mapping |
| webMAN `peek.lv2` of 0x8000000300000000 to 0x80000003FFFFFFFF, the 4.93 kernel's area for the memory that it maps with 1 MB pages | suspected | on 2026-11-17 `cellgov ps3 peek --host <console> --space lv2 --width 8 --address <two words> --out <file>` read +0x0 and +0x48 of the network device object at 0x800000030007B380; the read reset its HTTP connection and the next peek found the console down; three peeks earlier in the same session read the TOC word, the TOC slot at 0x800000000034AC60 and the object pointer at 0x80000000004068B0, all in the kernel image's segments, and each was clean; the kernel's map function takes a base by page size [OFW-4.93 lv2_kernel a:0x80000000002746ac-0x80000000002747f8]: 0x8000000100000000 for 4 KB pages, 0x8000000200000000 for 64 KB pages and 0x8000000300000000 for 1 MB pages; the PP of these mappings is not read, nothing has read the 4 KB and 64 KB areas, and the cause is not found |
| webMAN `peek.lv1` of 0x24003810000 to 0x240038101FF, the first page of the MMIO region of the USB host controller of bus 1 device 1 (region 0x3810000, real address 0x24003810000) | confirmed | on 2026-11-25 `cellgov ps3 peek --host <console> --space lv1 --width 4 --address <three words> --reads 2 --out <file>` read +0x0, +0x4 and +0x8 of the region, which hold the controller's EHCI capability registers; the queue's status check answered, the peek page's HTTP read timed out, and the next request found the runner unable to reach the console; the operator then found the system degraded until a restart: the XMB was very slow, the webMAN and CFW restart options did not load, and the turn-off dialog did not open; a power cycle restored it; the read is real-address device MMIO, the first that any peek made, and an EHCI register read has no side effect in the specification; whether the hypervisor's peek load reaches device MMIO with a safe access is not known, and the cause is not found |
| webMAN `peek.lv1` of 0x400000000 to 0xFFFFFFFFFFFFFFFF, above lv1 RAM; first crash at 0x400000000 via a chased non-pointer | suspected | The range covers every lv1 address at or above the end of lv1 RAM, because no runner check proves such an address backed. on 2026-11-27 (UTC) `cellgov ps3 peek --host <console> --space lv1 --width 8 --address 0x400000000` read one doubleword. A chain of earlier peeks in the same session took the address from the doubleword at +24 of the object at +88 of the game OS partition, which held 0x0000000400000000 and so was not an lv1 heap pointer. Six earlier reads of lv1 data and heap in the chain were clean. The read returned no word, and the operator found the console crashed and restarted it. Two automatic reads of 0x48 and 0x30 followed the failure. Whether 0x400000000 is unbacked or a device window is not known, and the cause is not found |
| webMAN `peek.lv1` of 0x24003010000 to 0x2400301FFFF, the MMIO region of the companion controller of bus 1 device 1 (region 0x3010000, 0x10000 bytes) | banned | an operator ruling bans every peek of a USB host controller's register page; the repository capture `lv1_repository_bus` gives the region and its size; no read of it has run |
| webMAN `peek.lv1` of 0x24003810000 to 0x2400381FFFF, the MMIO region of the USB host controller of bus 1 device 1 (region 0x3810000, 0x10000 bytes) | banned | an operator ruling bans every peek of a USB host controller's register page; the repository capture `lv1_repository_bus` gives the region and its size; the confirmed row above covers its first page |
| webMAN `peek.lv1` of 0x24003020000 to 0x2400302FFFF, the MMIO region of the companion controller of bus 1 device 2 (region 0x3020000, 0x10000 bytes) | banned | an operator ruling bans every peek of a USB host controller's register page; the repository capture `lv1_repository_bus` gives the region and its size; no read of it has run |
| webMAN `peek.lv1` of 0x24003820000 to 0x2400382FFFF, the MMIO region of the USB host controller of bus 1 device 2 (region 0x3820000, 0x10000 bytes) | banned | an operator ruling bans every peek of a USB host controller's register page; the repository capture `lv1_repository_bus` gives the region and its size; no read of it has run |
| webMAN `peek.lv2` of 0x8000000100001000 to 0x8000000100010FFF, the kernel's mapping of the companion controller registers of bus 1 device 1 | banned | an operator ruling bans every peek of a USB host controller's register page and its kernel mapping; the capture `lv2_ohci_root_hub_ports` gives the mapping's address, and the region size 0x10000 comes from `lv1_repository_bus`; no read of it has run |
| webMAN `peek.lv2` of 0x8000000100011000 to 0x8000000100020FFF, the kernel's mapping of the USB host controller registers of bus 1 device 1 | banned | an operator ruling bans every peek of a USB host controller's register page and its kernel mapping; the capture `lv2_device_register_copies` gives the mapping's address and its length 0x10000; no read of it has run |
| webMAN `peek.lv2` of 0x8000000100031000 to 0x8000000100040FFF, the kernel's mapping of the USB host controller registers of bus 1 device 2 | banned | an operator ruling bans every peek of a USB host controller's register page and its kernel mapping; the capture `lv2_device_register_copies` gives the mapping's address and its length 0x10000; no read of it has run |

A `banned` row names a range that no crash has named. An operator
ruling forbids every peek of it, and the runner refuses it as it
refuses a crash row.

## Peek method rule

The crash at 0x400000000 came from chasing unvalidated words as pointers:
a script read a word and sent its value as the next peek address. These
rules follow from it:

- Derive and check every lv1 peek address by hand before it is sent. It
  must lie inside lv1 RAM, and it is never a value just read.
- Never send a scripted chain of peeks, and never send a read whose
  address is built from a variable that can be empty.

The runner enforces the RAM part of the first rule.
`tests/micro/lv1_ram_bound.tsv` records the end of lv1 RAM and the
committed capture that gives it. The runner refuses an lv1 peek whose
page is not wholly below that end. While the file does not exist, it
admits an lv1 peek only of a page that a committed lv1 capture
(`tests/micro/lv1_<name>/peek/`) already read, and refuses every other.
`tests/micro/lv1_peek_spaces.tsv` gives the space of each capture
file, and only a file declared `lv1` names a page.
The capture `lv1_repository_mu` records the end: 0x10000000.
