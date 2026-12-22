# The EHCI USB host controllers

The facts of the EHCI USB host controllers of the PS3 system bus, and
of the accesses to them that the 4.93 kernel makes in its controller
reset and start. They come from the EHCI specification, the Linux PS3
platform and EHCI drivers, the console captures of the microtest
suite, and the decrypted 4.93 `lv2_kernel.self`, read with
`cellgov dev disasm`. The items of `cellgov_ps3_abi::hw::ehci` point
here. [../README.md](../README.md) gives the form of a page.

## The register space

| Fact | Citation |
| --- | --- |
| lv1's repository gives the MMIO region at slot 2 of devices 1 and 2 of bus 1 the region type `EHCI_REGION_TYPE`. | `BUS_CAPTURE` |
| Linux names the region type `EHCI_REGION_TYPE` `PS3_REG_TYPE_SB_EHCI`, and the device type 4 `PS3_DEV_TYPE_SB_USB`. | Linux `arch/powerpc/platforms/ps3/platform.h` |
| The low byte of the word at +0 of each region, the capability length, is 0x10. | `DEVICE_REGISTER_READS` |
| The low 4 bits of the word at +4 of each region, the port count, are 2. | `DEVICE_REGISTER_READS` |
| The kernel accesses the registers at the capability length in the order of an EHCI halt and reset. | `EHCI_RESET_READERS` |
| The operational registers start at the region base plus the capability length. | [EHCI p:17 s:2.3] |
| Linux sets `big_endian_mmio` for these controllers. | Linux `drivers/usb/host/ehci-ps3.c`, `ps3_ehci_hc_reset` |

## The controller reset

| Fact | Citation |
| --- | --- |
| The reset function holds the operational base in r11. | [OFW-4.93 lv2_kernel a:0x80000000002422B4] |
| The reset first stores 0 to USBINTR. | [OFW-4.93 lv2_kernel a:0x80000000002422DC] |
| After the USBINTR store, the reset clears Run/Stop in USBCMD. | [OFW-4.93 lv2_kernel a:0x80000000002422E0-0x80000000002422F0] |
| After the Run/Stop clear, the reset polls HCHalted in USBSTS. | [OFW-4.93 lv2_kernel a:0x80000000002422F4-0x8000000000242334] |
| After the HCHalted poll, the reset sets HCRESET in USBCMD. | [OFW-4.93 lv2_kernel a:0x8000000000242338-0x8000000000242344] |
| After the HCRESET store, the reset polls HCRESET until it is 0. | [OFW-4.93 lv2_kernel a:0x8000000000242348-0x8000000000242380] |
| After the controller start, the kernel loads USBCMD and writes the word back with Periodic Schedule Enable set. | [OFW-4.93 lv2_kernel a:0x8000000000245ECC-0x8000000000245ED4] |
| After the USBINTR store of the start, the kernel loads CONFIGFLAG and writes the word back with the Configure Flag set. | [OFW-4.93 lv2_kernel a:0x8000000000245EDC-0x8000000000245EE4] |

## The PS3 setup registers

| Fact | Citation |
| --- | --- |
| The caller of the reset calls the register write helper two times after the reset returns. | [OFW-4.93 lv2_kernel a:0x80000000002422B4] [OFW-4.93 lv2_kernel a:0x800000000023F924] |
| The first call passes the offset 0x94 and `INSNREG01_BURST_COUNTS`. | [OFW-4.93 lv2_kernel a:0x8000000000245998-0x80000000002459AC] |
| The second call passes the offset 0x9C and `INSNREG03_BURST_ENABLE`. | [OFW-4.93 lv2_kernel a:0x80000000002459B0-0x80000000002459C0] |
| The register write helper stores the word at the region's mapping plus the offset. | [OFW-4.93 lv2_kernel a:0x800000000023F964] |
| Linux writes `INSNREG01_BURST_COUNTS` to `insnreg01` and then `INSNREG03_BURST_ENABLE` to `insnreg03`. | Linux `drivers/usb/host/ehci-ps3.c`, `ps3_ehci_setup_insnreg` |
| The kernel sets `INSNREG02_KERNEL_BIT` only when the word that it compares with 0x300100 is greater. | [OFW-4.93 lv2_kernel a:0x80000000002459C8-0x80000000002459DC] [OFW-4.93 lv2_kernel a:0x8000000000245F00-0x8000000000245F34] |
| The register read helper loads the word at the offset 0x98 and stores it to a stack slot of the caller. | [OFW-4.93 lv2_kernel a:0x800000000023F9E8-0x800000000023F9EC] |
| The caller loads the slot, sets `INSNREG02_KERNEL_BIT`, and calls the register write helper with the offset 0x98 and that word. | [OFW-4.93 lv2_kernel a:0x8000000000245F00-0x8000000000245F34] |
| The kernel calls the register read helper from one instruction only. | [OFW-4.93 lv2_kernel a:0x8000000000245F10] |

## `PORTSC`

| Fact | Citation |
| --- | --- |
| The port status function gets the port number in the low byte of r4. | [OFW-4.93 lv2_kernel a:0x8000000000243898] |
| The port status function loads PORTSC of that port once and builds a port status in the halfword at r5. | [OFW-4.93 lv2_kernel a:0x80000000002438C4-0x8000000000243A64] |
| The port status takes one bit from each of Current Connect Status, Port Enabled, Over-current Active, Suspend, Port Reset and Port Power. | [OFW-4.93 lv2_kernel a:0x80000000002438C4-0x8000000000243A64] |
| The port power function gets the port number in r4 and loads PORTSC of that port once. | [OFW-4.93 lv2_kernel a:0x8000000000243BE8] |
| When Port Power is 0, the port power function stores the loaded word back with Port Power set. | [OFW-4.93 lv2_kernel a:0x8000000000243C18-0x8000000000243C2C] |

## The schedule address registers

| Fact | Citation |
| --- | --- |
| The address function takes a structure of the kernel's DMA pool. | [OFW-4.93 lv2_kernel a:0x80000000002400E0] |
| With r5 = 0, the address function returns the structure's offset in the pool plus the pool's bus address. | [OFW-4.93 lv2_kernel a:0x8000000000240104-0x8000000000240130] |
| The kernel links two queue heads to each other. | [OFW-4.93 lv2_kernel a:0x8000000000245C5C-0x8000000000245CDC] |
| The kernel stores the bus address of the first of the two queue heads to ASYNCLISTADDR. | [OFW-4.93 lv2_kernel a:0x8000000000245CEC] |
| Before the ASYNCLISTADDR store, the kernel loads r28 from +128 of its state. | [OFW-4.93 lv2_kernel a:0x8000000000245CC4] |
| The doubleword at +128 of the kernel's state holds the operational base. | [OFW-4.93 lv2_kernel a:0x8000000000245914-0x8000000000245924] |
| The kernel passes the periodic frame list to the address function in r24. | [OFW-4.93 lv2_kernel a:0x8000000000245E54-0x8000000000245E64] |
| The kernel stores the bus address of the periodic frame list to PERIODICLISTBASE. | [OFW-4.93 lv2_kernel a:0x8000000000245E6C] |
| Before the PERIODICLISTBASE store, the kernel loads r29 from +128 of its state. | [OFW-4.93 lv2_kernel a:0x8000000000245E4C] |
| Linux writes the DMA address of the periodic frame list to PERIODICLISTBASE, and the DMA address of the first queue head of the asynchronous list to ASYNCLISTADDR. | Linux `drivers/usb/host/ehci-hcd.c`, `ehci_run` |

## The schedule that the kernel builds

| Fact | Citation |
| --- | --- |
| The kernel writes each word of its schedule with a big-endian `stw`. | [OFW-4.93 lv2_kernel a:0x8000000000245C5C-0x8000000000245EC8] |
| The asynchronous list of the kernel holds 4 queue heads. | [OFW-4.93 lv2_kernel a:0x8000000000245C5C-0x8000000000245EC8] |
| The entries of the kernel's periodic frame list reach a tree of 511 queue heads. | [OFW-4.93 lv2_kernel a:0x8000000000245C5C-0x8000000000245EC8] |
| The kernel programs a periodic frame list of 256 entries. | [OFW-4.93 lv2_kernel a:0x8000000000245C5C-0x8000000000245EC8] [OFW-4.93 lv2_kernel a:0x8000000000245818-0x8000000000245F40] |
| The kernel does not read HCCPARAMS. | [OFW-4.93 lv2_kernel a:0x8000000000245818-0x8000000000245F40] |
