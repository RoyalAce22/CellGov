# lv2_ehci_hcsparams

A hardware probe. It reads, once, the structural parameters word
(HCSPARAMS) of the EHCI host controller of bus 1 device 1 on the
reference console, through the running 4.93 kernel's own mapping of the
controller's registers.

Bit 4 of HCSPARAMS is Port Power Control (PPC), and bits 3:0 are
N_PORTS [EHCI p:15 s:2.2.3]. After a host controller reset, the Port
Power bit of each PORTSC is NOT PPC [EHCI p:26 s:2.3.9]. The kernel
keeps only bits 3:0 of the word
[OFW-4.93 lv2_kernel a:0x8000000000245918] (`lv2_device_register_copies`),
and no other source gives PPC. This probe is the only source.

## The read

The capability registers start at the region's first byte: CAPLENGTH
(byte +0), a reserved byte, HCIVERSION (halfword +2) and HCSPARAMS
(word +4) [EHCI p:13 s:2.2]. The kernel maps the region of bus address
0x3810000 at 0x8000000100011000 (`lv2_device_register_copies`).

The CFW's lv2 peek, syscall 6, is a doubleword load. So the one read of
a controller register is the doubleword at 0x8000000100011000. It is the
smallest aligned span that the peek can read and that holds HCSPARAMS.
The probe makes it once.

## Method

- Firmware 4.93, the `cech20-cex-493` reference profile.
- The probe first reads the eleven kernel words that
  `lv2_device_register_copies` captured on 2026-11-20, in the order the
  kernel's pointers lead from one to the next: the TOC word, the TOC
  slot and global pointer of the controller manager, the manager's
  kind 1 controller, the controller's device object, kind word and
  register address, the device's mapping, and the mapping's bus address,
  effective address and length. It reads each one only when every word
  before it holds its captured value, and it makes the controller read
  only when all eleven do. Every address is a constant in the program.
- It reads no other controller register, calls nothing in the kernel
  and writes no kernel memory.
- The controller pages are banned for every other read
  (`tests/micro/console_crashes.md`). An lv1 peek of this page's first
  0x200 bytes crashed the console on 2026-11-25. The operator allowed
  this one read on 2026-12-15, with the crash risk.

`cgov_frame.bin` holds the 12 reads as (address, doubleword) pairs: the
eleven locator words, then the controller read. A skipped read holds
address 0 and doubleword 0.
