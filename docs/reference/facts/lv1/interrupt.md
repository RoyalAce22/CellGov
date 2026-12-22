# The interrupt hypercalls

The facts of the interrupt hypercalls of `cellgov_lv1`: the interrupt
state bitmaps, the event receive ports, the irq outlets, the plugs,
`end_of_interrupt_ext`, `did_update_interrupt_mask`, `pause`,
`send_event_locally` and the partition's object table. Their ABI facts
are in `cellgov_ps3_abi::lv1`. They come from the decrypted 4.93
`lv1.self`, read with `cellgov dev disasm`, and from captures of the
reference console. One section covers one hypercall or one lv1
function. The connect of an event receive port to a device is on
[network.md](network.md), and the irq outlets of a logical SPE are on
[spe.md](spe.md). [../README.md](../README.md) gives the form of a
page.

## `construct_io_irq_outlet`

| Fact | Citation |
| --- | --- |
| The handler binds the outlet to the interrupt id. | [OFW-4.93 lv1 a:0x2C0760-0x2C0778] |
| lv1's io irq table holds the outlet of an interrupt id in its entry at +40 + 24 x id. | [OFW-4.93 lv1 a:0x2C03F8-0x2C0424] |
| The bind fails while the entry holds an outlet whose word at +8, shifted right by 2, is not 0. | [OFW-4.93 lv1 a:0x2C03F8-0x2C0424] |
| On the console, the word at +8 of each bound outlet is 4. | `IO_IRQ_OUTLET_CAPTURE` |
| Whether the bind fails also depends on a second word of the io irq table. | [OFW-4.93 lv1 a:0x2C0428-0x2C0438] |
| lv1 loads its io irq table from one global word. | [OFW-4.93 lv1 a:0x2C06AC-0x2C06B8] |
| When the bind fails, the handler returns `IO_IRQ_OUTLET_BUSY_R3`. | [OFW-4.93 lv1 a:0x2C0770-0x2C0778] [OFW-4.93 lv1 a:0x2C0940-0x2C0950] |
| The object constructor takes the outlet's id from the partition's free-id bitmap. | [OFW-4.93 lv1 a:0x2CA3DC-0x2CA3EC] |

## `destruct_io_irq_outlet`

| Fact | Citation |
| --- | --- |
| The handler checks the word at +136 of the object against the word of the TOC slot at r2 - 10536. | [OFW-4.93 lv1 a:0x2BFF54-0x2BFF60] |
| The worker of `construct_logical_spe` gives the object constructor the word 0 for +136 of the outlets of classes 0 and 1. | [OFW-4.93 lv1 a:0x315A64-0x315A70] [OFW-4.93 lv1 a:0x315BE8-0x315BF0] [OFW-4.93 lv1 a:0x3192C0] |
| For the outlet of class 2, the worker gives the word of the TOC slot at r2 - 488. | [OFW-4.93 lv1 a:0x319310] |
| The word of the TOC slot at r2 - 488 is not the word of the TOC slot at r2 - 10536. | [OFW-4.93 lv1 a:0x359E54] [OFW-4.93 lv1 a:0x357714] |
| The word of the TOC slot at r2 - 6032 is not the word of the TOC slot at r2 - 10536. | [OFW-4.93 lv1 a:0x3588A8] [OFW-4.93 lv1 a:0x357710] |

## The event function

| Fact | Citation |
| --- | --- |
| The event function starts at 0x2DF808. | [OFW-4.93 lv1 a:0x2DF808] |
| The event function returns at once while the object's pending byte is set. | [OFW-4.93 lv1 a:0x2DF864-0x2DF86C] |
| The event function then sets the pending byte. | [OFW-4.93 lv1 a:0x2DF87C] |
| For a connected object, the event function then raises the plug's bit in the shadow of the plug's thread. | [OFW-4.93 lv1 a:0x2DF8BC-0x2DF8C8] |

## The raise function

| Fact | Citation |
| --- | --- |
| The raise function starts at 0x2C65B8. | [OFW-4.93 lv1 a:0x2C65B8] |
| The raise function changes nothing for a bit that the shadow holds. | [OFW-4.93 lv1 a:0x2C65F8-0x2C661C] |
| The raise function then sets the bit in the shadow, and stores the shadow doubleword in the thread's bitmap. | [OFW-4.93 lv1 a:0x2C6620-0x2C6634] |
| For a paused thread, the raise function ANDs the bit with the mask doubleword. | [OFW-4.93 lv1 a:0x2C6628] [OFW-4.93 lv1 a:0x2C6680-0x2C6690] |
| A nonzero result clears the pause flag and runs the wake list. | [OFW-4.93 lv1 a:0x2C6694-0x2C66DC] |
| For a thread other than the caller, the raise function sends the thread an interprocessor interrupt. | [OFW-4.93 lv1 a:0x2C663C-0x2C6650] [OFW-4.93 lv1 a:0x2C6720-0x2C672C] |

## The clear function

| Fact | Citation |
| --- | --- |
| The clear function starts at 0x2C3794. | [OFW-4.93 lv1 a:0x2C3794] |
| The clear function clears the plug's bit in the shadow. | [OFW-4.93 lv1 a:0x2C37C0-0x2C37D4] |
| The clear function then stores the shadow doubleword through +1728 of the thread's context. | [OFW-4.93 lv1 a:0x2C37D8] |

## The test of the shadow against the mask

| Fact | Citation |
| --- | --- |
| lv1's return tests the thread's status shadow against its mask. | [OFW-4.93 lv1 a:0x0FC4-0x1010] |
| The pause step tests the thread's status shadow against its mask. | [OFW-4.93 lv1 a:0x2C6930-0x2C695C] |
| The wake check tests the thread's status shadow against its mask. | [OFW-4.93 lv1 a:0x2C6B40-0x2C6B70] |
