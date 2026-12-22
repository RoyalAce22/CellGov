# Hardware fact pages

The facts of the hardware units that CellGov models, read from the
hardware documents, from the firmware images, from the Linux PS3
drivers and from captures of the reference console. One
page covers one hardware unit. [../README.md](../README.md) gives the
form of a page.

| Page | Hardware unit |
| --- | --- |
| [address_space.md](address_space.md) | The PS3 user-process address space: the stacks, the RSX and SPU windows, the image pages. |
| [audio_output.md](audio_output.md) | The audio output device and its path from the syscalls to the hypercalls. |
| [controller_input.md](controller_input.md) | The controller input path from the pad syscalls to the USB host controllers. |
| [device_register.md](device_register.md) | The system bus device registers that the kernel reads. |
| [ehci.md](ehci.md) | The EHCI USB host controllers. |
| [mfc.md](mfc.md) | The MFC: its command queue, its commands and its transfer times. |
| [ohci.md](ohci.md) | The OHCI USB host controllers. |
| [ppu.md](ppu.md) | The PPE core: the time base, the MSR, the SPRs, the MMU, floating point, the machine check, and the `sc`, `lq` and unaligned vector encodings. |
| [ppu_branch.md](ppu_branch.md) | The PPE branch targets, real and 32-bit addressing modes, the MSR on a mode switch, and the MSR and save-restore registers on an interrupt. |
| [ppu_interrupt.md](ppu_interrupt.md) | The PPE interrupt priority and the mediated external interrupt that lv1 delivers. |
| [ppu_load_store.md](ppu_load_store.md) | The PPE scalar loads and stores: the string loads. |
| [ppu_storage.md](ppu_storage.md) | The PPE storage subsystem: the L1 and L2 caches, the ERAT, the prefetch engine, the store queues and the barriers. |
| [ppu_supervisor.md](ppu_supervisor.md) | The PPE supervisor forms: the moves of a reserved SPR and the trace after an MSR move. |
| [ppu_timing.md](ppu_timing.md) | The PPE instruction pipeline: fetch, the execution units, microcode, the two threads and the system call path. |
| [ppu_translation.md](ppu_translation.md) | The PPE address translation: the storage interrupt order, storage protection, the reference and change bits, aliases, and the hypervisor real modes. |
| [ppu_vector.md](ppu_vector.md) | The PPE vector unit: the vector element loads. |
| [rsx.md](rsx.md) | The RSX command stream: the command headers and the semaphore and report methods. |
| [spu.md](spu.md) | The SPU core: the channels, the mailboxes, the ISA, the clock and the issue costs. |
