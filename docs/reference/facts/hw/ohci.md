# The OHCI USB host controllers

The facts of the OpenHCI companion controllers of the PS3 system bus,
and of the accesses that the 4.93 kernel makes to their registers. They
come from the decrypted 4.93 `lv2_kernel.self`, read with
`cellgov dev disasm`, from the OpenHCI specification, from the Linux PS3
platform and OHCI driver files, and from the lv1 repository capture.
The items of `cellgov_ps3_abi::hw::ohci` and of the companion
controller model of `cellgov_boot` point here.
[../README.md](../README.md) gives the form of a page.

## The register space

| Fact | Citation |
| --- | --- |
| lv1's repository gives the MMIO region at slot 1 of devices 1 and 2 of bus 1 the region type `OHCI_REGION_TYPE`. | `BUS_CAPTURE` |
| Linux names the region type `OHCI_REGION_TYPE` as `PS3_REG_TYPE_SB_OHCI`. | Linux `arch/powerpc/platforms/ps3/platform.h` |
| The kernel stores to the offsets of HcInterruptDisable, HcCommandStatus and HcControl from the region base in the order of a controller halt. | [OFW-4.93 lv2_kernel a:0x800000000024A818-0x800000000024A820] [OFW-4.93 lv2_kernel a:0x800000000024A838] [OFW-4.93 lv2_kernel a:0x800000000024A83C] |
| The kernel accesses each register as a big-endian word. | [OFW-4.93 lv2_kernel a:0x800000000024A824] [OFW-4.93 lv2_kernel a:0x800000000024A830] |
| Linux sets the big-endian MMIO quirk for these controllers. | Linux `drivers/usb/host/ohci-ps3.c`, `ps3_ohci_hc_reset` |

## HcRhPortStatus

| Fact | Citation |
| --- | --- |
| The kernel's walk of the root ports computes the offset of the word of port n as `HC_RH_PORT_STATUS` plus 4 times (n - 1). | [OFW-4.93 lv2_kernel a:0x800000000024AD48-0x800000000024AD68] |
| Table 7-1 prints the offset of the word of port NDP as 54h + 4*NDP, 4 bytes past the word that one word per port from 54h gives. | [OHCI p:109 s:7] |

## The controller halt

| Fact | Citation |
| --- | --- |
| The halt function starts at this address. | [OFW-4.93 lv2_kernel a:0x800000000024A7F4] |
| The halt function holds the register base in r11. | [OFW-4.93 lv2_kernel a:0x800000000024A814] |
| The halt function stores all ones to HcInterruptDisable. | [OFW-4.93 lv2_kernel a:0x800000000024A818-0x800000000024A820] |
| The halt function clears bits 5 to 2 of HcControl and writes every other bit back. | [OFW-4.93 lv2_kernel a:0x800000000024A824-0x800000000024A830] |
| The halt function stores HostControllerReset to HcCommandStatus. | [OFW-4.93 lv2_kernel a:0x800000000024A800] [OFW-4.93 lv2_kernel a:0x800000000024A838] |
| The halt function stores 0 to HcControl. | [OFW-4.93 lv2_kernel a:0x800000000024A834] [OFW-4.93 lv2_kernel a:0x800000000024A83C] |
| The halt function loads HcControl and keeps no bit of it. | [OFW-4.93 lv2_kernel a:0x800000000024A840-0x800000000024A844] |
| The halt function does not poll HostControllerReset between its store to HcCommandStatus and its store of 0 to HcControl. | [OFW-4.93 lv2_kernel a:0x800000000024A838] [OFW-4.93 lv2_kernel a:0x800000000024A83C] |
| The `lwz r0,4(r11)` at this address loads HcControl. | [OFW-4.93 lv2_kernel a:0x800000000024A824] |
| The `rlwinm r0,r0,26,4,31` at +0x828 and the `rlwinm r0,r0,6,0,31` at +0x82C clear bits 5:2 and keep bits 1:0. | [OFW-4.93 lv2_kernel a:0x800000000024A824-0x800000000024A830] |
| `rlwinm` rotates the low word left by SH and ANDs it with a mask of ones from bit MB+32 to bit ME+32. | [PPC-Book1 p:73 s:3.3.12] |
| The `stw r0,4(r11)` at this address stores the cleared word to HcControl. | [OFW-4.93 lv2_kernel a:0x800000000024A830] |
| The `li` at +0x834 sets r0 to 0 for the `stw r0,4(r11)` at this address. | [OFW-4.93 lv2_kernel a:0x800000000024A83C] |
| The `ld` at +0x844 overwrites r9, which the `lwz r9,4(r11)` at this address loads. | [OFW-4.93 lv2_kernel a:0x800000000024A840] |

## The controller setup

| Fact | Citation |
| --- | --- |
| The setup makes, in this order, the pointer stores, the Root Hub stores, the load of HcRhDescriptorA, the frame stores, the enable store, and the load and store of HcControl. | [OFW-4.93 lv2_kernel a:0x800000000024EAE0] [OFW-4.93 lv2_kernel a:0x800000000024EC58] [OFW-4.93 lv2_kernel a:0x800000000024EC60] [OFW-4.93 lv2_kernel a:0x800000000024ECC0] [OFW-4.93 lv2_kernel a:0x800000000024ECC8] [OFW-4.93 lv2_kernel a:0x800000000024ECCC] [OFW-4.93 lv2_kernel a:0x800000000024ECD4] |
| The setup function calls the halt of `OHCI_HALT_READERS` at +0x884, before its pointer stores. | [OFW-4.93 lv2_kernel a:0x800000000024A7F4] [OFW-4.93 lv2_kernel a:0x800000000024E884] [OFW-4.93 lv2_kernel a:0x800000000024EAE0] |
| Each pointer store takes the register base from the doubleword at offset 136 of the controller's record in r31. | [OFW-4.93 lv2_kernel a:0x800000000024EAE0] [OFW-4.93 lv2_kernel a:0x800000000024EBB8] [OFW-4.93 lv2_kernel a:0x800000000024EBD8] |
| The `stw r3,24(r29)` to HcHCCA takes r29 from the `ld` at +0xA90 and r3 from the `bl` at +0xACC. | [OFW-4.93 lv2_kernel a:0x800000000024EAE0] |
| The `stw r0,32(r27)` to HcControlHeadED takes r27 from the `ld` at +0xB88, and r0 from the `mr r0,r3` at +0xBA8 after the `bl` at +0xB9C. | [OFW-4.93 lv2_kernel a:0x800000000024EBB8] |
| The `stw r0,40(r26)` to HcBulkHeadED takes r26 from the `ld` at +0xBA4, and r0 from the `mr r0,r3` at +0xBC8 after the `bl` at +0xBC0. | [OFW-4.93 lv2_kernel a:0x800000000024EBD8] |
| The Root Hub stores take the register base from the doubleword at offset 136 of the controller's record. | [OFW-4.93 lv2_kernel a:0x800000000024EC48] |
| The `stw r0,72(r11)` to HcRhDescriptorA writes 0x900 from the `li` at +0xC50. | [OFW-4.93 lv2_kernel a:0x800000000024EC58] |
| The `stw r9,76(r11)` to HcRhDescriptorB writes 0x60000 from the `lis` at +0xC54. | [OFW-4.93 lv2_kernel a:0x800000000024EC5C] |
| The `stb r0,48(r31)` at +0xC6C stores the low byte of the HcRhDescriptorA word that the `lwz r0,72(r11)` loads. | [OFW-4.93 lv2_kernel a:0x800000000024EC60] |
| The `li r0,15` at +0xC78 overwrites the loaded HcRhDescriptorA word. | [OFW-4.93 lv2_kernel a:0x800000000024EC60] |
| The frame stores take the register base from the doubleword at offset 136 of the controller's record. | [OFW-4.93 lv2_kernel a:0x800000000024ECA4] |
| The `stw r0,52(r9)` to HcFmInterval writes 0x27782EDF from the `lis` at +0xCA8 and the `ori` at +0xCB0. | [OFW-4.93 lv2_kernel a:0x800000000024ECC0] |
| The `stw r10,64(r9)` to HcPeriodicStart writes 0x2A2F from the `li` at +0xCB4. | [OFW-4.93 lv2_kernel a:0x800000000024ECC4] |
| The enable store takes the register base from the same doubleword at offset 136 of the controller's record. | [OFW-4.93 lv2_kernel a:0x800000000024ECC8] |
| The `stw r11,16(r9)` to HcInterruptEnable writes 0x80000053 from the `lis` at +0xCAC and the `ori` at +0xCB8. | [OFW-4.93 lv2_kernel a:0x800000000024ECC8] |
| The `ori r0,r0,0xBF` at +0xCD0 sets bits 7 and 5:0 of the HcControl word that the `lwz r0,4(r9)` loads. | [OFW-4.93 lv2_kernel a:0x800000000024ECCC] |
| The `stw r0,4(r9)` at this address stores the word back to HcControl. | [OFW-4.93 lv2_kernel a:0x800000000024ECD4] |
| The setup function branches to its shared exit after the store back to HcControl. | [OFW-4.93 lv2_kernel a:0x800000000024ECD8] |

## The interrupt handler

| Fact | Citation |
| --- | --- |
| The handler starts at this address and gets the controller's record in r3. | [OFW-4.93 lv2_kernel a:0x800000000024F62C] |
| The handler keeps the controller's record in r28. | [OFW-4.93 lv2_kernel a:0x800000000024F640] |
| The handler takes the register base from the doubleword at offset 136 of the controller's record. | [OFW-4.93 lv2_kernel a:0x800000000024F690] |
| The handler ANDs the loaded HcInterruptStatus and HcInterruptEnable words. | [OFW-4.93 lv2_kernel a:0x800000000024F69C] |
| A branch tests SO in the result of the AND. | [OFW-4.93 lv2_kernel a:0x800000000024F6A0-0x800000000024F6A8] |
| A branch tests WDH in the result of the AND. | [OFW-4.93 lv2_kernel a:0x800000000024F6AC-0x800000000024F6B4] |
| A branch tests SF in the result of the AND. | [OFW-4.93 lv2_kernel a:0x800000000024F6B8-0x800000000024F6C0] |
| A branch tests RD in the result of the AND. | [OFW-4.93 lv2_kernel a:0x800000000024F748-0x800000000024F750] |
| A branch tests UE in the result of the AND. | [OFW-4.93 lv2_kernel a:0x800000000024F754-0x800000000024F75C] |
| A branch tests FNO in the result of the AND. | [OFW-4.93 lv2_kernel a:0x800000000024F760-0x800000000024F768] |
| A branch tests RHSC in the result of the AND. | [OFW-4.93 lv2_kernel a:0x800000000024F76C-0x800000000024F774] |
| A branch tests OC in the result of the AND. | [OFW-4.93 lv2_kernel a:0x800000000024F778-0x800000000024F780] |
| The `and` at +0x69C is the only use of the HcInterruptStatus word in r11 before the `mr` at +0x6FC or the `ld` at +0x8C0 overwrites it. | [OFW-4.93 lv2_kernel a:0x800000000024F694] |
| The `and` at +0x69C is the only use of the HcInterruptEnable word in r0 before the `rlwinm` at +0x6AC or the `li` at +0x830 overwrites it. | [OFW-4.93 lv2_kernel a:0x800000000024F698] |
| Two stores of the kernel set an enable bit: the setup's enable store, which sets `OHCI_ENABLED_SOURCES` and MIE, and the endpoint-reclaim store, which sets `OHCI_RECLAIM_SOURCES`. | [OFW-4.93 lv2_kernel a:0x800000000024ECC8] [OFW-4.93 lv2_kernel a:0x800000000024F15C] |
| When an enable bit is a known 0, the result of the AND does not depend on its status bit. | [OFW-4.93 lv2_kernel a:0x800000000024F69C] |
| Each store to HcInterruptStatus takes the register base from the doubleword at offset 136 of the record, and stores one status bit that an `li` or `lis` sets. | [OFW-4.93 lv2_kernel a:0x800000000024F62C] |
| The `stw r0,12(r9)` at this address stores `HC_INTERRUPT_SF`, with r9 from the `ld` at +0x6C4 and r0 from the `li` at +0x6D0. | [OFW-4.93 lv2_kernel a:0x800000000024F6DC] |
| The `stw r0,12(r9)` at this address stores `HC_INTERRUPT_OC`, with r9 from the `ld` at +0x7D8 and r0 from the `lis` at +0x7DC. | [OFW-4.93 lv2_kernel a:0x800000000024F7E0] |
| The `stw r0,12(r9)` at this address stores `HC_INTERRUPT_FNO`, with r9 from the `ld` at +0x7E8 and r0 from the `li` at +0x7F0. | [OFW-4.93 lv2_kernel a:0x800000000024F7F8] |
| The `stw r0,12(r9)` at this address stores `HC_INTERRUPT_RD`, with r9 from the `ld` at +0x80C and r0 from the `li` at +0x814. | [OFW-4.93 lv2_kernel a:0x800000000024F81C] |
| The `stw r0,12(r10)` at this address stores `HC_INTERRUPT_SO`, with r0 from the `li` at +0x830. | [OFW-4.93 lv2_kernel a:0x800000000024F838] |
| The `bne` at +0x6A8 branches to +0x830 with r10 from the `ld` at +0x690. | [OFW-4.93 lv2_kernel a:0x800000000024F838] |
| The `stw r0,12(r9)` at this address stores `HC_INTERRUPT_RHSC`, with r9 from the `ld` at +0x858 and r0 from the `li` at +0x85C. | [OFW-4.93 lv2_kernel a:0x800000000024F864] |
| The `stw r0,12(r9)` at this address stores `HC_INTERRUPT_UE`, with r9 from the `ld` at +0x884 and r0 from the `li` at +0x888. | [OFW-4.93 lv2_kernel a:0x800000000024F890] |
| The `stw r0,12(r11)` at this address stores `HC_INTERRUPT_WDH`, with r11 from the `ld` at +0x8C0 and r0 from the `li` at +0x8C8. | [OFW-4.93 lv2_kernel a:0x800000000024F8D4] |

## The endpoint reclaim

| Fact | Citation |
| --- | --- |
| The endpoint-reclaim function starts at this address and takes an endpoint descriptor out of the schedule. | [OFW-4.93 lv2_kernel a:0x800000000024F088] |
| The function sets the descriptor's sKip bit. | [OFW-4.93 lv2_kernel a:0x800000000024F0E0-0x800000000024F0E8] |
| The function puts the descriptor on the list at offset 208 of the controller's record. | [OFW-4.93 lv2_kernel a:0x800000000024F088] |
| The handler's SF branch walks the list at offset 208 of the record and frees each descriptor. | [OFW-4.93 lv2_kernel a:0x800000000024F6B8-0x800000000024F6C0] [OFW-4.93 lv2_kernel a:0x800000000024F6CC-0x800000000024F738] |
| The function takes the register base from the doubleword at offset 136 of the controller's record. | [OFW-4.93 lv2_kernel a:0x800000000024F114] |
| The `stw r0,16(r10)` at this address writes `HC_INTERRUPT_SF` to HcInterruptEnable, with r0 from the `li` at +0x150. | [OFW-4.93 lv2_kernel a:0x800000000024F15C] |
| The handler makes a call with the doubleword at offset 88 of the controller's record before its loads of HcInterruptStatus and HcInterruptEnable. | [OFW-4.93 lv2_kernel a:0x800000000024F664-0x800000000024F674] |
| The reclaim function makes the same call before its store to HcInterruptEnable. | [OFW-4.93 lv2_kernel a:0x800000000024F0C0-0x800000000024F0C8] |
| The reclaim function makes the paired call with that doubleword after its store. | [OFW-4.93 lv2_kernel a:0x800000000024F154] [OFW-4.93 lv2_kernel a:0x800000000024F168] |

## The periodic schedule

| Fact | Citation |
| --- | --- |
| The kernel builds an interrupt tree of 63 EDs. | [OFW-4.93 lv2_kernel a:0x800000000024EB24-0x800000000024EB4C] |
| The kernel stores HcHCCA with a plain `stw` and swaps no byte. | [OFW-4.93 lv2_kernel a:0x800000000024EAE0] |
| The kernel stores each entry of the interrupt table with a plain `stw` and swaps no byte. | [OFW-4.93 lv2_kernel a:0x800000000024EB38] |
| The kernel stores the NextED word of each ED with a plain `stw` and swaps no byte. | [OFW-4.93 lv2_kernel a:0x800000000024EAFC] |
| The kernel sets the control word of each ED to 0x00004000. | [OFW-4.93 lv2_kernel a:0x800000000024EB44] |
| The kernel stores the control word of each ED with a plain `stw`. | [OFW-4.93 lv2_kernel a:0x800000000024EB4C] |
| Dword 0 of an ED holds MPS in bits 26:16 and K in bit 14. | [OHCI p:16 s:4.2.1] |
| Linux runs these controllers with little-endian descriptors: `config PPC_PS3` selects `USB_OHCI_LITTLE_ENDIAN` and does not select `USB_OHCI_BIG_ENDIAN_DESC`. | Linux `arch/powerpc/platforms/ps3/Kconfig` |
