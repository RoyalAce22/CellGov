# lv2_external_return_srr1

A hardware probe. It reads back, from the running 4.93 kernel's memory,
the SRR1 of an external interrupt that lv1 raised on the return from a
hypercall. lv1 raises an external interrupt on two paths, and they give
SRR1 different values:

- On the return from a hypercall, SRR1 is the MSR that the `sc` saved
  [OFW-4.93 lv1 a:0x18F0-0x18F8].
- In lv1's external interrupt handler, SRR1 is the HSRR1 of the interrupt
  [OFW-4.93 lv1 a:0x188C-0x18C0], in which the PPE set bit 33
  [CBE-Handbook p:277 s:9.8]. The `lv2_external_srr1` capture shows it.

## The call that the return belongs to

The kernel's idle thread calls lv1_pause in a loop with MSR[EE] = 1, and
the address after the `sc` is 0x8000000000265188
[OFW-4.93 lv2_kernel a:0x800000000026517c-0x8000000000265188]. An
interrupt that ends the pause has this address in SRR0.

## How a sample names its interrupt

The external entry and the decrementer entry build the same frame
[OFW-4.93 lv2_kernel a:0x800000000007db8c-0x800000000007dc40]
[OFW-4.93 lv2_kernel a:0x800000000007e698-0x800000000007e740]. Two words
tell the interrupts apart:

- r11, at +0x98 of the frame. A return that raises an external interrupt
  puts the vector, 0x500, in the saved pc
  [OFW-4.93 lv1 a:0x18FC-0x1914], and every return through `hrfid` loads
  r11 from the saved pc [OFW-4.93 lv1 a:0x1038-0x103C]. So r11 is 0x500
  after a return that raised an external interrupt. After any other
  return it is the address after the `sc`. A second interrupt at the same
  address, after the kernel's `rfid`, finds the same r11.
- The handler's return address, at stack top - 416. The external entry
  calls its handler [OFW-4.93 lv2_kernel a:0x800000000007dd20-0x800000000007dd28]
  and the handler stores the address there
  [OFW-4.93 lv2_kernel a:0x8000000000008af4-0x8000000000008b04]. The
  decrementer entry does the same
  [OFW-4.93 lv2_kernel a:0x800000000007e788-0x800000000007e790]
  [OFW-4.93 lv2_kernel a:0x800000000002a318-0x800000000002a320]. Later
  calls on this stack overwrite the word.

So an external entry with r11 = 0x500 and no cause bit in SRR1 is an
interrupt that lv1's return raised.

## Method

- Firmware 4.93, the `cech20-cex-493` reference profile.
- The records, their locators and the frames are those of
  `lv2_external_srr1`.
- The probe reads each word through the CFW's lv2 peek, syscall 6. It
  reads the locators first and reads the frames only when each locator
  holds its stock value. It reads no kernel code and writes no kernel
  memory.
- For about 8 s it reads the four words of both frames twice, and keeps a
  sample when the two reads agree. One interrupt can give many samples,
  because a frame stays until the next interrupt.

The counts change from run to run. The set of SRR1 values of each class
is the answer.
