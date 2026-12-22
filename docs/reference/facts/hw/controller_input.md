# The controller input path

The facts of how the 4.93 kernel finds its controllers and reads their
state, from a title's pad read down to the USB host controllers. They
come from the decrypted 4.93 `lv2_kernel.self`, read with
`cellgov dev disasm`, from the LV2 caller census, and from the
reference console. The items of `cellgov_ps3_abi::hw::controller_input`
point here. [../README.md](../README.md) gives the form of a page.

## The controller path

| Fact | Citation |
| --- | --- |
| `sys/external/libio.sprx` calls syscalls 500 and 502, and no syscall of the USB driver interface (530 to 559). | `docs/reference/lv2/tables/caller.tsv` |
| The HID manager keeps one class object for each device type, and the pad class reads a table of 16 controller slots. | `CONTROLLER_PATH` |
| A module can register a controller and insert its data with syscalls 570 to 575. | `CONTROLLER_PATH` |
| Below the kernel, the only devices that carry controller state are the USB host controllers of devices 1 and 2 of bus 1. | `CONTROLLER_PATH` |
| Each of the two devices has one EHCI and one OpenHCI register region, their DMA windows and their device interrupts. | `CONTROLLER_PATH` |
| The HID manager, the pad table and the pad driver syscalls hold no `sc` instruction. | [OFW-4.93 lv2_kernel a:0x80000000000C3080-0x80000000000C5100] [OFW-4.93 lv2_kernel a:0x80000000000C7000-0x80000000000C7A00] [OFW-4.93 lv2_kernel a:0x8000000000286000-0x8000000000296400] |
| The kernel code that fills the pad table's controller slots reaches the slots only through indirect calls. | `CONTROLLER_PATH` |

## The HID manager and the pad syscalls

| Fact | Citation |
| --- | --- |
| The open of a port by `sys_hid_manager_open` calls the open method of the type's class object and allocates the port's 128-byte buffer. | [OFW-4.93 lv2_kernel a:0x800000000028883C-0x80000000002888BC] |
| The handle of `sys_hid_manager_read` holds the device type in bits 15:8 (1 to 3) and the port in bits 7:0 (0 to 0x3F). | [OFW-4.93 lv2_kernel a:0x8000000000288DCC-0x8000000000288DF0] |
| The read zeroes the port's 128-byte buffer before the class object fills it. | [OFW-4.93 lv2_kernel a:0x8000000000288E64-0x8000000000288E80] |
| The read calls the method of the class object that the package id selects. | [OFW-4.93 lv2_kernel a:0x8000000000288E84-0x8000000000288F8C] |
| The read copies the buffer out. | [OFW-4.93 lv2_kernel a:0x80000000000C31CC-0x80000000000C31F0] |
| The handler of `sys_pad_ldd_register_controller` calls the pad driver manager. | [OFW-4.93 lv2_kernel a:0x80000000000C7988] |
| The handler of `sys_pad_ldd_data_insert` copies 132 bytes in from the caller. | [OFW-4.93 lv2_kernel a:0x80000000000C76F0-0x80000000000C7704] |
| The handler of `sys_pad_ldd_data_insert` gives the bytes to the pad driver manager. | [OFW-4.93 lv2_kernel a:0x80000000000C7740-0x80000000000C7748] |
| The kernel's boot calls the HID manager's set-up. | [OFW-4.93 lv2_kernel a:0x80000000002337E8] |
| The set-up registers three class objects. | [OFW-4.93 lv2_kernel a:0x80000000000C40B0] [OFW-4.93 lv2_kernel a:0x80000000000C40E0] [OFW-4.93 lv2_kernel a:0x80000000000C4120] |
| The three class objects have the types 2, 3 and 1. | [OFW-4.93 lv2_kernel a:0x80000000000D62B8] [OFW-4.93 lv2_kernel a:0x80000000000D8064] [OFW-4.93 lv2_kernel a:0x80000000000E0B44-0x80000000000E0B50] |
| The registration puts each class object in the slot of its type. | [OFW-4.93 lv2_kernel a:0x8000000000288378-0x8000000000288394] |
| The methods of the class object of type 1 call the pad table. | [OFW-4.93 lv2_kernel a:0x80000000000E0BD4] |
| The pad table is one object of 264 bytes. | [OFW-4.93 lv2_kernel a:0x8000000000289C60] |
| The pad table has 16 controller slots from offset 96. | [OFW-4.93 lv2_kernel a:0x8000000000289B88-0x8000000000289BE8] |
| The pad driver manager is one object of 192 bytes. | [OFW-4.93 lv2_kernel a:0x80000000002955D0] |
| A data insert queues the bytes at offset 344 of the controller's record. | [OFW-4.93 lv2_kernel a:0x8000000000295B8C-0x8000000000295BA0] |

## The host controller registers

| Fact | Citation |
| --- | --- |
| The root hub port status function of an EHCI controller is at this address. | [OFW-4.93 lv2_kernel a:0x8000000000243898] |
| The function descriptor of the EHCI root hub port status function gives that entry. | [OFW-4.93 lv2_kernel a:0x800000000033B968] |
| The EHCI root hub port status function loads PORTSC once and builds the port status. | `CONTROLLER_PATH` |
| The OpenHCI interrupt handler's walk of the root ports takes the register base from offset 136 of the controller's record. | [OFW-4.93 lv2_kernel a:0x800000000024AD4C] |
| The walk loads the port's HcRhPortStatus. | [OFW-4.93 lv2_kernel a:0x800000000024AD68] |
| The walk stores 0x001F0000, which clears the five change bits. | [OFW-4.93 lv2_kernel a:0x800000000024AD64-0x800000000024AD6C] |
| On ConnectStatusChange (bit 16), the walk calls the connect handling. | [OFW-4.93 lv2_kernel a:0x800000000024AD70-0x800000000024AD7C] |
| The root hub port status function of an OpenHCI controller is at this address. | [OFW-4.93 lv2_kernel a:0x800000000024ADE4] |
| The function descriptor of the OpenHCI root hub port status function gives that entry. | [OFW-4.93 lv2_kernel a:0x800000000033BFB0] |
| The OpenHCI root hub port status function returns bits 15:0 of HcRhPortStatus as the port status and bits 31:16 as the port change. | [OFW-4.93 lv2_kernel a:0x800000000024AE2C-0x800000000024AE34] |

## The DMA and the devices

| Fact | Citation |
| --- | --- |
| An OpenHCI controller delivers an interrupt transfer, such as a pad report, through the HCCA and the endpoint descriptors of the periodic schedule. | `CONTROLLER_PATH` |
| At the XMB, the EHCI interrupt of each device and the OpenHCI interrupt of device 1 hold an outlet. | `GAME_OS_IO_IRQ_OUTLETS` |
| At the XMB, the OpenHCI interrupt of device 2 holds no outlet. | `GAME_OS_IO_IRQ_OUTLETS` |
