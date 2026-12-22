# The audio output device

The facts of the 4.93 kernel's audio path, from a title's
`sys_rsxaudio` calls down to the audio device behind lv1. They come
from the decrypted 4.93 `lv2_kernel.self`, read with
`cellgov dev disasm`, from the LV2 caller census, and from the Linux
PS3 sound and AV drivers. The items of `cellgov_ps3_abi::hw::audio_output`
point here. [../README.md](../README.md) gives the form of a page.

## The audio path

| Fact | Citation |
| --- | --- |
| The firmware's `sys/external/liblv2.sprx` is the only module that calls the syscalls 650 to 659. | `docs/reference/lv2/tables/caller.tsv` |
| The syscall handlers call one driver in the kernel. Only the driver's functions access the device or make a device hypercall. | `AUDIO_PATH` |
| The driver maps two pages of the GPU's devices with `gpu_device_map`. | [OFW-4.93 lv2_kernel a:0x8000000000119FA4-0x8000000000119FAC] [OFW-4.93 lv2_kernel a:0x8000000000119FF4-0x8000000000119FFC] |
| Page 1 holds the device's interrupt outlet at offset 0. | [OFW-4.93 lv2_kernel a:0x800000000011A140-0x800000000011A154] |
| Page 2 holds the audio registers of `AUDIO_REGISTERS`. | `AUDIO_PATH` |
| Linux maps the same two pages. | Linux `sound/ppc/snd_ps3.c`, `snd_ps3_allocate_irq` and `snd_ps3_driver_probe` |
| The device reads the samples by DMA through one I/O segment. The driver maps the title's shared memory into that segment with `put_iopte`. | [OFW-4.93 lv2_kernel a:0x8000000000119E18-0x8000000000119E20] |
| The device takes one block of samples for each kick of a DMA channel, and a completed block raises the device interrupt. | `AUDIO_PORTS` |
| The driver's interrupt handler passes the port number to the kernel and kicks the port's next block. | `AUDIO_PORTS` |
| The kernel's AV manager requests reach lv1 through the virtual UART syscalls 368 and 369. | `AUDIO_PATH` |
| Linux sends the audio mode to the AV manager over a virtual UART port. | Linux `drivers/ps3/ps3av.c`, `ps3av_vuart_write` |

## The syscalls

| Fact | Citation |
| --- | --- |
| `sys_rsxaudio_initialize` opens the device. | [OFW-4.93 lv2_kernel a:0x80000000000EC850] |
| `sys_rsxaudio_initialize` closes the device again on a failure. | [OFW-4.93 lv2_kernel a:0x80000000000EC888] |
| `sys_rsxaudio_finalize` closes the device. | [OFW-4.93 lv2_kernel a:0x80000000000ECAE4] |
| `sys_rsxaudio_import_shared_memory` maps the shared memory into the I/O segment. | [OFW-4.93 lv2_kernel a:0x80000000000EC9D4] |
| `sys_rsxaudio_unimport_shared_memory` checks that the device is open. | [OFW-4.93 lv2_kernel a:0x80000000000ED5E0] |
| `sys_rsxaudio_create_connection` copies in the IDs of the kernel objects of the three ports and accesses no device. | [OFW-4.93 lv2_kernel a:0x80000000000ECD88-0x80000000000ECE10] |
| `sys_rsxaudio_close_connection` removes the device interrupt. | [OFW-4.93 lv2_kernel a:0x80000000000ECCA0] |
| `sys_rsxaudio_prepare_process` sets up the device interrupt. | [OFW-4.93 lv2_kernel a:0x80000000000ECBD0] |
| `sys_rsxaudio_start_process` starts the DMA channels. | [OFW-4.93 lv2_kernel a:0x80000000000EC63C] |
| `sys_rsxaudio_stop_process` mutes the outputs and stops the DMA channels. | [OFW-4.93 lv2_kernel a:0x80000000000EC564] |
| `sys_rsxaudio_get_dma_param` returns one of two values that the open saved, selected by its second argument (0 or 1), and accesses no device. | [OFW-4.93 lv2_kernel a:0x80000000000ECF20-0x80000000000ECF54] |

## The driver functions

| Fact | Citation |
| --- | --- |
| The open maps page 1 and page 2. | [OFW-4.93 lv2_kernel a:0x8000000000119FA4-0x8000000000119FAC] [OFW-4.93 lv2_kernel a:0x8000000000119FF4-0x8000000000119FFC] |
| The open allocates an I/O segment of 0x20000 bytes. | [OFW-4.93 lv2_kernel a:0x800000000011A108-0x800000000011A118] |
| The open keeps the doubleword at offset 0 of page 1 as the interrupt outlet. | [OFW-4.93 lv2_kernel a:0x800000000011A140-0x800000000011A154] |
| The close releases the I/O segment. | [OFW-4.93 lv2_kernel a:0x8000000000119EF0] |
| The close unmaps page 2 and page 1. | [OFW-4.93 lv2_kernel a:0x8000000000119F18-0x8000000000119F20] [OFW-4.93 lv2_kernel a:0x8000000000119EAC-0x8000000000119EB4] |
| The import maps the pages of the shared memory into the I/O segment. | [OFW-4.93 lv2_kernel a:0x8000000000119E18-0x8000000000119E20] |
| The set-up of the device's DMA base calls `gpu_attribute` with 0x100 and 7. | [OFW-4.93 lv2_kernel a:0x8000000000119578-0x8000000000119584] |
| Linux makes the same `gpu_attribute` call with 0x100 and 7. | Linux `sound/ppc/snd_ps3.c`, `snd_ps3_audio_set_base_addr` |
| The interrupt set-up connects the outlet. | [OFW-4.93 lv2_kernel a:0x8000000000119670] |
| The interrupt removal disconnects the outlet. | [OFW-4.93 lv2_kernel a:0x8000000000119540] |
| The stop clears the interrupt enable and waits for each of the ten channels to go idle. | [OFW-4.93 lv2_kernel a:0x80000000001194A0-0x80000000001194E8] |
| The kick of a port's next block polls the channel's busy bit at most 1001 times, with a delay after each busy poll. | [OFW-4.93 lv2_kernel a:0x80000000001193EC-0x8000000000119414] |
| After the polls, the kick writes the source, the destination, the size and the kick, also when the channel stays busy. | [OFW-4.93 lv2_kernel a:0x8000000000119464-0x8000000000119468] |
| The interrupt handler loops until no bit of `AX_IS` or `INTR_0` that it handles is set. | [OFW-4.93 lv2_kernel a:0x80000000001199D4-0x80000000001199F4] |

## The hypercalls

| Fact | Citation |
| --- | --- |
| The open maps page 2 with `gpu_device_map` at this site. | [OFW-4.93 lv2_kernel a:0x8000000000119FFC] |
| The open passes `allocate_io_segment` the size 0x20000 and the flag of pages of 4 KB. | [OFW-4.93 lv2_kernel a:0x800000000011A108-0x800000000011A118] |
| The flag of pages of 4 KB selects page shift 12. | [OFW-4.93 lv2_kernel a:0x800000000007D188-0x800000000007D1A4] |
| The `allocate_io_segment` call sets I/O space 0. | [OFW-4.93 lv2_kernel a:0x800000000007D13C-0x800000000007D148] |
| The `gpu_attribute` call passes 0x100 and 7. | [OFW-4.93 lv2_kernel a:0x8000000000119578-0x8000000000119584] |
| The interrupt set-up reaches the `connect_irq_plug_ext` `sc` through the function at this address. | [OFW-4.93 lv2_kernel a:0x8000000000013E1C] |
| Inside that function, the call at this site reaches the `sc`. | [OFW-4.93 lv2_kernel a:0x8000000000013E48] |

## `AUDIO_PORTS`

| Fact | Citation |
| --- | --- |
| The start of processing programs the two start channels of a port and kicks them when the first word of the port's kernel object is not 0. | [OFW-4.93 lv2_kernel a:0x8000000000119740-0x80000000001197E0] |
| The census does not give the meaning of the first word of a port's kernel object. | `AUDIO_PORTS` |
| The interrupt handler tests one bit of `INTR_0` for each port. On that bit it passes the port number to the kernel and kicks the port's next block. | `AUDIO_PORTS` |
