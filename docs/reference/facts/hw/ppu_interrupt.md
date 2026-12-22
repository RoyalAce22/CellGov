# The PPE interrupts

The facts of the PPE interrupts that the interrupt delivery of
`cellgov_ppu` rests on: the order in which the PPE takes the interrupts
between two instructions, and the path of a mediated external interrupt
through lv1. They come from the PowerPC books, the CBE handbook and the
4.93 lv1 image. The items that point here are in the `unit::interrupt`
module of `cellgov_ppu`. The MSR bits and the save-restore registers of
an interrupt are on [ppu_branch.md](ppu_branch.md), sections "MSR bits
on an interrupt" and "Interrupts and the save-restore registers".
[../README.md](../README.md) gives the form of a page.

## Interrupt priority

| Fact | Citation |
| --- | --- |
| External, decrementer and hypervisor decrementer exceptions have equal priority, and the processor may take any one of them. | [PPC-Book3 p:76 s:5.8] |
| Table 9-39: the PPE ranks the external interrupt above the decrementer interrupt. | [CBE-Handbook p:291 s:9.10] |
| Table 9-39: the PPE ranks the trace interrupt above the external and decrementer interrupts. | [CBE-Handbook p:291 s:9.10] |
| There is no relative priority between direct and mediated external exceptions. | [CBE-Handbook p:276 s:9.7] |

## Mediated external interrupt

| Fact | Citation |
| --- | --- |
| lv1 sets the guest's SRR0 and SRR1 from the saved HSRR0 and HSRR1 and enters the vector at +496 of the thread's context. | [OFW-4.93 lv1 a:0x18AC-0x18C0] |
| After a mediated take, lv1 reloads HSRR0 and HSRR1 from the values that the take saved. | [OFW-4.93 lv1 a:0x1AF8-0x1B10] |
| After a mediated take, lv1 reloads SRR0 and SRR1 from the values that they held before the take. | [OFW-4.93 lv1 a:0x1B2C-0x1B40] |
