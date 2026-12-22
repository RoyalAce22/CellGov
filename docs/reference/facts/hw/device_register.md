# The system bus device registers

The facts of the register words that the 4.93 kernel reads from the
MMIO regions of the system bus devices before its first store to each
region. They come from the decrypted 4.93 `lv2_kernel.self`, read with
`cellgov dev disasm`, and from a capture on the reference console. The
items of `cellgov_ps3_abi::hw::device_register` point here.
[../README.md](../README.md) gives the form of a page.

## `DEVICE_REGISTER_READS`

| Fact | Citation |
| --- | --- |
| The function at this address reads the two words of the MMIO region of the controller that it receives. | [OFW-4.93 lv2_kernel a:0x8000000000245818] |
| The function keeps the low byte of the word at +0 as the offset of the registers that it accesses next. | [OFW-4.93 lv2_kernel a:0x8000000000245914-0x8000000000245924] |
| The function keeps the low 4 bits of the word at +4, and refuses them at 0. | [OFW-4.93 lv2_kernel a:0x8000000000245918-0x800000000024592C] |
| The function keeps no other bit of the two words. | [OFW-4.93 lv2_kernel a:0x8000000000245914-0x8000000000245924] [OFW-4.93 lv2_kernel a:0x8000000000245918-0x800000000024592C] |
| For devices 1 and 2 of bus 1, the kernel's copy of the low byte of the word at +0 is 0x10, and its copy of the low 4 bits of the word at +4 is 2. | `DEVICE_REGISTER_CAPTURE` |
