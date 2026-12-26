# lv2_external_srr1

A hardware probe. It reads back, from the running 4.93 kernel's memory,
the SRR1 that the kernel saved when it took an interrupt. A user program
spins, so lv1's external interrupt handler enters the kernel's external
vector from user code, and SRR1 shows the bits that lv1 passed on.

## Where the values sit

The records and their locators are the ones that `lv2_logical_ppe_record`
reads. That capture also reads the interrupt stack pointer of each
record, 0x800000000036a500 and 0x800000000036b500, at +0x18 and +0x20.

- The kernel's external vector goes to its external entry
  [OFW-4.93 lv2_kernel a:0x8000000000000544].
- The entry takes the stack pointer at +0x18 of the record that SPRG0
  names, and builds a 320-byte frame below it
  [OFW-4.93 lv2_kernel a:0x800000000007db8c-0x800000000007dbc0].
- It stores SRR0 at +0x18 and SRR1 at +0x20 of the frame
  [OFW-4.93 lv2_kernel a:0x800000000007dc14-0x800000000007dc20].
- The decrementer entry builds the same frame and stores the same
  registers [OFW-4.93 lv2_kernel a:0x800000000007e698-0x800000000007e720].
- The system call entry builds its frame on the thread's own stack
  [OFW-4.93 lv2_kernel a:0x8000000000275a90-0x8000000000275ab4], so a
  peek does not overwrite the interrupt frame.
- After an interrupt that switches threads, the kernel pops the frame
  and calls functions on the same stack from a 112-byte frame
  [OFW-4.93 lv2_kernel a:0x8000000000276854]
  [OFW-4.93 lv2_kernel a:0x8000000000276a48-0x8000000000276a4c]. A
  callee can store that frame's address, stack top - 112, over the saved
  SRR1. The probe drops and counts a sample that holds this address.

## What the values mean

- SRR1 bits 33 and 42 both 0: a decrementer interrupt, or an external
  interrupt that lv1 raised on the return from a hypercall.
- SRR1 bit 33 alone: a direct external interrupt that lv1's handler
  passed on with the HSRR1 of the interrupt
  [CBE-Handbook p:277 s:9.8] [OFW-4.93 lv1 a:0x188C-0x18C0].
- SRR1 bits 33 and 42: an external interrupt that LPCR[MER] caused.

User code makes no hypercall, so a sample with SRR0 in the spin loop
never comes from the return from a hypercall.

User code runs with MSR[EE] = 1. lv1's handler sets LPCR[MER] for a
thread with MSR[EE] = 0
[OFW-4.93 lv1 a:0x1870-0x187C] [OFW-4.93 lv1 a:0x18D0-0x18DC], and
enters the vector of a thread that spins. So bits 33 and 42 with SRR0 in
the spin loop show a second interrupt. It came while the kernel handled
a first interrupt with MSR[EE] = 0, and the thread took it at the spin
loop's next instruction, after the kernel's `rfid`. The capture does not
show how far the kernel's handler was when the second one came.

## Method

- Firmware 4.93, the `cech20-cex-493` reference profile.
- The probe reads each word through the CFW's lv2 peek, syscall 6. It
  reads the locators first and reads the frames only when each locator
  holds its stock value. It reads no kernel code and writes no kernel
  memory.
- It spins for about 250 us, reads both frames twice, keeps a sample
  when the two reads agree, and repeats 8000 times.

The counts change from run to run. The set of SRR1 values for the spin
loop is the answer.
