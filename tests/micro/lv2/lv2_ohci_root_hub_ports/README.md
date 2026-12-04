# lv2_ohci_root_hub_ports

A read-only capture, in lv2 on the reference console, of the object in
which the running 4.93 kernel keeps the root hub of the OpenHCI
companion controller of device 1 of bus 1. The kernel reads
HcRhDescriptorA of the controller once and keeps its low byte,
NumberDownstreamPorts, in two places of the object. The capture reads
those copies. It never reads a controller register.

CellGov answers the kernel's read of NumberDownstreamPorts from this
capture (`cellgov_ps3_abi::hw::ohci::OHCI_ROOT_HUB_PORTS`). The test
`ohci_root_hub_console_tests` holds that fact to the capture.

No probe runs, so this directory has no manifest and no runner frame.
The files under `peek/cech20-cex-493/` hold the words the reads
returned, as `cellgov ps3 peek` wrote them.

## What the kernel reads and keeps

The method at [OFW-4.93 lv2_kernel a:0x800000000024E83C] receives the
object in r3 and keeps it in r31
[OFW-4.93 lv2_kernel a:0x800000000024E874]. It loads the register base
from the doubleword at +136 [OFW-4.93 lv2_kernel a:0x800000000024EC48]
and then does these steps:

| Instruction | Step |
|---|---|
| [OFW-4.93 lv2_kernel a:0x800000000024EC58] `stw r0,72(r11)` | stores 0x900 to HcRhDescriptorA |
| [OFW-4.93 lv2_kernel a:0x800000000024EC5C] `stw r9,76(r11)` | stores 0x60000 to HcRhDescriptorB |
| [OFW-4.93 lv2_kernel a:0x800000000024EC60] `lwz r0,72(r11)` | loads HcRhDescriptorA |
| [OFW-4.93 lv2_kernel a:0x800000000024EC6C] `stb r0,48(r31)` | keeps the low byte as the byte at +48 |
| [OFW-4.93 lv2_kernel a:0x800000000024EC74] `lbz r11,48(r31)` and [OFW-4.93 lv2_kernel a:0x800000000024EC84] `stb r11,2(r10)` | copies that byte to +10 (r10 is r31 + 8 [OFW-4.93 lv2_kernel a:0x800000000024EC4C]) |

The `li r0,15` at [OFW-4.93 lv2_kernel a:0x800000000024EC78] overwrites
r0, so the code uses no other bit of the loaded word. The bytes at +8
to +15 are a USB hub descriptor that the method builds: +8 is 15
[OFW-4.93 lv2_kernel a:0x800000000024EC80], +9 is 0x29, the hub
descriptor type [OFW-4.93 lv2_kernel a:0x800000000024EC70], and +10 is
the port count.

NumberDownstreamPorts is a read-only field whose value is specific to
the implementation [OHCI p:124 s:7.4.1]. The store of 0x900 writes 0
to it, but a store does not change it, so each copy holds the count
that the controller gives.

## How the capture finds the object

The kernel keeps its USB controllers in one manager object
(`tests/micro/lv2/lv2_device_register_copies`). The builder at
[OFW-4.93 lv2_kernel a:0x800000000024FCE0] does these steps:

1. It allocates 456 bytes [OFW-4.93 lv2_kernel a:0x800000000024FD30].
2. It calls the constructor at [OFW-4.93 lv2_kernel a:0x800000000024B6FC]
   with the first device argument
   [OFW-4.93 lv2_kernel a:0x800000000024FD58]. The constructor stores
   the class 0x80000000003638B0 at +0
   [OFW-4.93 lv2_kernel a:0x800000000024B798] and a doubleword of the
   device's mapping at +136 [OFW-4.93 lv2_kernel a:0x800000000024B7C0].
3. It stores the object at +16 of the manager
   [OFW-4.93 lv2_kernel a:0x800000000024FD5C].
4. It calls the method at +16 of the class
   [OFW-4.93 lv2_kernel a:0x800000000024FD60-0x800000000024FD78].

The doubleword at +16 of the class, 0x800000000033C238, is a function
descriptor whose code address is the method above.

## Method

- The console is the reference profile `cech20-cex-493`. `cellgov ps3
  status` passed the profile before the reads, with the console cool.
- On 2026-11-26, `cellgov ps3 peek --space lv2 --width 8` read the
  doublewords below after the console had booted to the XMB. The reads
  ran in two commands: the manager pointer and +16 of the manager,
  then five doublewords of the object.
- The command read each page twice, and the two reads of every word
  agree. It wrote nothing to lv1 or lv2, used no poke, sent no system
  call or hypercall and installed nothing on the console.
- Every address is in the first 16 MiB of the kernel's address space.
  No row of `tests/micro/console_crashes.tsv` covers these addresses.
- No address is MMIO. The doubleword at +136 is the effective address
  of the controller's registers. The capture records it and reads
  nothing there.
- No console-identifying value is in this directory.

## Files

| File | Rows | Holds |
|---|---|---|
| `manager.tsv` | 2 | the global pointer to the manager, and +16 of the manager |
| `object.tsv` | 5 | +0, +8, +40, +48 and +136 of the object |

## The values

| Address | Doubleword | Meaning |
|---|---|---|
| 0x8000000000474c00 | 0x80000000004b0600 | the manager, as in the earlier capture |
| 0x80000000004b0610 | 0x80000000004dc600 | the object, as in the earlier capture |
| 0x80000000004dc600 | 0x80000000003638b0 | the class that the constructor stores |
| 0x80000000004dc608 | 0x0f29020040000000 | the hub descriptor: 15, 0x29, and 2 ports at +10 |
| 0x80000000004dc628 | 0x80000000004ac780 | the device object of device 1 |
| 0x80000000004dc630 | 0x0200000000000001 | the byte at +48 is 2 |
| 0x80000000004dc688 | 0x8000000100001000 | the effective address of the registers |

So the companion controller of device 1 has 2 downstream ports. Both
copies agree.

## Cross-checks

- The device object at +40 is the one that the earlier capture gives
  for device 1 (its mapping holds the bus address 0x3810000).
- HcRhDescriptorA is at +0x48 of the registers [OHCI p:108 s:7], and
  0x8000000100001048 is the effective address of the store at
  [OFW-4.93 lv2_kernel a:0x800000000024EC58] in a CellGov boot of the
  same kernel.
- The kernel's store to HcRhDescriptorB sets PortPowerControlMask bits
  for ports 1 and 2 only, and HCSPARAMS of the EHCI controller of
  device 1 gives 2 ports. Both agree with the count, but neither is a
  source for it.
- No object of this class is at +32 or +40 of the manager, so the
  capture gives no count for the companion controller of device 2.
