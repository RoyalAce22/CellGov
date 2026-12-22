# The logical SPE hypercalls

The facts of the logical SPE hypercalls of `cellgov_lv1` and of their
ABI facts in `cellgov_ps3_abi::lv1::spe`. They come from the decrypted
4.93 `lv1.self` and 4.93 LV2 kernel, read with `cellgov dev disasm`,
from captures of the reference console, and from the Cell architecture
document. One section covers one hypercall or one handler path.
[../README.md](../README.md) gives the form of a page.

## `destruct_logical_spe`

| Fact | Citation |
| --- | --- |
| The lock helper returns `DESTRUCT_LOGICAL_SPE_NO_ENTRY_R3` when the doubleword at +184 of the SPE holds `DESTRUCT_LOGICAL_SPE_BUSY_BIT`. | [OFW-4.93 lv1 a:0x2F9B48-0x2F9B58] [OFW-4.93 lv1 a:0x2F9C90-0x2F9CA0] |
| The function at 0x2F9738 stores its r4 in the doubleword at +184 of the SPE in its r3. | [OFW-4.93 lv1 a:0x2F9738] |
| Of the callers of the function at 0x2F9738, only the type 0, type 1 and type 2 teardowns give it a value with `DESTRUCT_LOGICAL_SPE_BUSY_BIT`. | [OFW-4.93 lv1 a:0x2FB468] [OFW-4.93 lv1 a:0x315DE8-0x315DFC] [OFW-4.93 lv1 a:0x318620] |
| The teardown of a type is slot +40 of the type's method table, for type 0, type 1 and type 2. | [OFW-4.93 lv1 a:0x362850] [OFW-4.93 lv1 a:0x363CA0] [OFW-4.93 lv1 a:0x363CE0] |
| The worker of each type stores the type's method table at +0 after the constructor returns. | [OFW-4.93 lv1 a:0x2FB7DC-0x2FB7E4] [OFW-4.93 lv1 a:0x31594C-0x315954] [OFW-4.93 lv1 a:0x318774-0x31877C] |
| Before the worker's store, and after a destructor resets +0, slot +40 of the table at +0 is the shared stub. | [OFW-4.93 lv1 a:0x318250-0x318254] [OFW-4.93 lv1 a:0x2B9884] |
| The base method table holds the shared stub in slot +40. | [OFW-4.93 lv1 a:0x3627A8] |
| The destroy method of `destruct_logical_spe` calls slot +40 of the table at +0. | [OFW-4.93 lv1 a:0x2FB0A0-0x2FB0B0] |
| The destroy method releases the SPE's id after the teardown. | [OFW-4.93 lv1 a:0x2FB168-0x2FB178] |
| One function copies the doubleword at +192 into +184 with no mask. | [OFW-4.93 lv1 a:0x2FACBC] [OFW-4.93 lv1 a:0x2FACE0] |
| The type 0, type 1 and type 2 teardowns each call the copy of +192 into +184. | [OFW-4.93 lv1 a:0x2FB450] [OFW-4.93 lv1 a:0x315ED8] [OFW-4.93 lv1 a:0x3185F4] |
| The SPE constructor stores its r7 at +192. | [OFW-4.93 lv1 a:0x2FA638] [OFW-4.93 lv1 a:0x2FA6B4] |
| The SPE constructor stores its r8 at +184. | [OFW-4.93 lv1 a:0x2FA64C] [OFW-4.93 lv1 a:0x2FA6AC] |
| The SPE constructor has two callers: the type 1 worker and the function at 0x2FB284. | a search of the image for calls to the constructor |
| The type 1 worker passes the SPE constructor `LOGICAL_SPE_TYPE_1_STATE` in r7 and `LOGICAL_SPE_TYPE_1_FLAGS` in r8. | [OFW-4.93 lv1 a:0x315928-0x315948] |
| The function at 0x2FB284 passes its own r6 to the constructor in r7. | [OFW-4.93 lv1 a:0x2FB294] [OFW-4.93 lv1 a:0x2FB2B4-0x2FB2BC] |
| The function at 0x2FB284 passes its own r7 to the constructor in r8. | [OFW-4.93 lv1 a:0x2FB29C] [OFW-4.93 lv1 a:0x2FB2B8] |
| The type 0 worker calls the function at 0x2FB284 with `LOGICAL_SPE_TYPE_0_STATE` in r6 and r7. | [OFW-4.93 lv1 a:0x2FB7B8-0x2FB7D8] |
| The type 2 worker calls the function at 0x2FB284 with `LOGICAL_SPE_TYPE_2_STATE` in r6 and r7. | [OFW-4.93 lv1 a:0x318750-0x318770] |
| For bit 37 of +184, the lock helper waits until the bit clears and returns no status. | [OFW-4.93 lv1 a:0x2F9B9C-0x2F9BC0] |
| For bit 38 of +184, the lock helper tests the bits again and returns no status. | [OFW-4.93 lv1 a:0x2F9A98] |
| After the wait, the lock helper takes its lock again and branches back to the test of bits 36, 37 and 38. | [OFW-4.93 lv1 a:0x2F9BC4-0x2F9C8C] |
| The function that drops the SPE's lock for a wait sets bit 37. | [OFW-4.93 lv1 a:0x2F9804-0x2F9830] |
| The function that takes the SPE's lock back clears bit 37. | [OFW-4.93 lv1 a:0x2F985C] [OFW-4.93 lv1 a:0x2F9920-0x2F992C] |
| The type 1 teardown calls the lock drop and the lock take-back, as the other two teardowns and four other methods do. | [OFW-4.93 lv1 a:0x315E08] [OFW-4.93 lv1 a:0x315E68] |
| Type 1 code sets bit 37 in five other places, such as this one. | [OFW-4.93 lv1 a:0x316344-0x316354] |
| Type 1 code clears bit 37 in one other place. | [OFW-4.93 lv1 a:0x3169C0-0x3169DC] |
| One function sets bit 38 and clears it inside one call. | [OFW-4.93 lv1 a:0x2F96CC-0x2F96DC] [OFW-4.93 lv1 a:0x2F9634-0x2F9648] |
| The destroy method calls each entry of the SPE's list at +88 with the code 2 before the teardown, and with the code 3 after it. | [OFW-4.93 lv1 a:0x2FB03C-0x2FB114] |
| lv1 has one atomic push onto a list head at +88, and the target of the entry that it adds returns for each code other than 3. | [OFW-4.93 lv1 a:0x3935F8-0x393610] [OFW-4.93 lv1 a:0x3948DC-0x3948E4] |
| The type 1 teardown sets the notifier port at +144 to 0 before the code 3 calls. | [OFW-4.93 lv1 a:0x315DD0-0x315DDC] |
| The notifier send returns without an event when the port at +144 is 0. | [OFW-4.93 lv1 a:0x2F997C-0x2F9984] |
| For the code 3, the target of the pushed entry unlinks and releases its owner. | [OFW-4.93 lv1 a:0x394730] |
| The constructor that pushes the entry has one caller. | [OFW-4.93 lv1 a:0x393524] [OFW-4.93 lv1 a:0x394B60] |
| The caller of that constructor has two callers. | [OFW-4.93 lv1 a:0x39023C] [OFW-4.93 lv1 a:0x3960A4] |
| One chain of callers up from them, with one call site per function, ends in the handler of hypercall 156. | [OFW-4.93 lv1 a:0x391DE4] [OFW-4.93 lv1 a:0x39ADD0] |
| The other chain of callers, with one call site per function, ends in the handler of hypercall 145. | [OFW-4.93 lv1 a:0x396C5C] [OFW-4.93 lv1 a:0x39E630] |
| No word in the image points to the descriptor of a function in the two chains, other than the TOC slots of the two handlers. | a search of the image for the descriptor addresses |
| A static initializer stores the handlers of 145 and 156 in the records for 145 and 156. | [OFW-4.93 lv1 a:0x397614] [OFW-4.93 lv1 a:0x39766C] |
| For each record, lv1 writes the code address of the record's handler into the slot of the record's number in the hypercall table. | [OFW-4.93 lv1 a:0x3AF43C-0x3AF478] |
| lv1 puts the Invalid HV Call function in the slots of 140 to 157 and 243. | [OFW-4.93 lv1 a:0x3152D8-0x315388] |
| lv1 makes that store when its one-time switch gets r3 0 and the check that the switch calls fails. | [OFW-4.93 lv1 a:0x30174C-0x301770] |
| The live table holds the Invalid HV Call function for 145 and 156. | `LIVE_TABLE_HANDLERS` |

## `clear_spe_interrupt_status`

| Fact | Citation |
| --- | --- |
| The type 1 worker passes the SPE constructor `LOGICAL_SPE_TYPE_1_FLAGS`, a value without `CLEAR_SPE_INTERRUPT_STATUS_ACTIVE_BIT`, for +184. | [OFW-4.93 lv1 a:0x315928-0x315948] |
| Of the type 1 writers of +184, only the SPE scheduler stores a value with `CLEAR_SPE_INTERRUPT_STATUS_ACTIVE_BIT`, `LOGICAL_SPE_TYPE_1_RUNNING_FLAGS`. | [OFW-4.93 lv1 a:0x3164CC-0x3164E0] |
| The scheduler stores `LOGICAL_SPE_TYPE_1_RUNNING_FLAGS` only on an SPE from one of its two run lists. | [OFW-4.93 lv1 a:0x317CC0-0x317CE4] [OFW-4.93 lv1 a:0x31808C-0x318098] [OFW-4.93 lv1 a:0x317FBC-0x317FC4] |
| Only the start method adds an SPE to the two run lists. | [OFW-4.93 lv1 a:0x315794] [OFW-4.93 lv1 a:0x315854] [OFW-4.93 lv1 a:0x317B40] |
| Only the worker of hypercall 99 calls the start method. | [OFW-4.93 lv1 a:0x31C43C-0x31C460] |
| The worker of hypercall 99 has four callers: hypercall 99 and three other functions. | [OFW-4.93 lv1 a:0x31C53C] [OFW-4.93 lv1 a:0x31CB60] [OFW-4.93 lv1 a:0x31CC50] [OFW-4.93 lv1 a:0x31CD28] |
| Only handlers of lv1's service requests call the three other functions. | [OFW-4.93 lv1 a:0x2B7F6C] [OFW-4.93 lv1 a:0x2B81D8] [OFW-4.93 lv1 a:0x2B8378] |

## `get_spe_irq_outlet`

| Fact | Citation |
| --- | --- |
| The worker of hypercall 78 calls the SPE's method through the lock helper of hypercall 54. | [OFW-4.93 lv1 a:0x2FC928-0x2FC964] |
| The lock helper calls the method only when the doubleword at +184 holds no bit of `SPE_CALL_BUSY_BITS`. | [OFW-4.93 lv1 a:0x2F9A98-0x2F9AA8] |
| Of the bits of `SPE_CALL_BUSY_BITS`, only `DESTRUCT_LOGICAL_SPE_BUSY_BIT` makes the lock helper return without the call. | [OFW-4.93 lv1 a:0x2F9B48-0x2F9B58] |
| The worker returns 0x0000_0002_FFFF_FFEF in r3 for a class above 2. | [OFW-4.93 lv1 a:0x2FC8F8-0x2FC908] |
| The worker returns 0x0000_0001_FFFF_FFFA in r3 for an id that names no SPE. | [OFW-4.93 lv1 a:0x2FC880-0x2FC8A0] |
| No failure path of the handler or the worker writes the outlet slot that the handler gives the worker. | [OFW-4.93 lv1 a:0x2FC968-0x2FCA94] [OFW-4.93 lv1 a:0x2FC738-0x2FC8BC] [OFW-4.93 lv1 a:0x2FC8F8-0x2FC908] |
| The outlet slot is the first local of the handler's 160-byte frame. | [OFW-4.93 lv1 a:0x2FC968] |
| The handler copies the outlet slot into the r4 of the reply. | [OFW-4.93 lv1 a:0x2FC968] [OFW-4.93 lv1 a:0x2FCA04-0x2FCA14] |
| Before the worker, the handler calls only code that writes below r1. | [OFW-4.93 lv1 a:0x27CC-0x27E0] |
| The hypercall vector loads each handler's stack from a word of the thread's area. | [OFW-4.93 lv1 a:0x0F94] |
| The hypercall vector opens one frame on that stack before it calls the handler. | [OFW-4.93 lv1 a:0x0FB4-0x0FB8] |
| Only the setup of the thread's area stores to the stack word of the area. | a search of the image for stores to the stack word of the thread's area |
| The setup of the thread's area clears the stack word. | [OFW-4.93 lv1 a:0x2C3D10] [OFW-4.93 lv1 a:0x2C3EA4] |
| The setup of the thread's area then stores a new stack in the stack word. | [OFW-4.93 lv1 a:0x2C4008-0x2C4034] |

## `construct_logical_spe`

| Fact | Citation |
| --- | --- |
| On the console, thread 1's record port takes id 12 while thread 0 is in hypercall 57. | `RECORD_PORT_CAPTURE` |
| The SPE takes id 11 before that port, and its three irq outlets take ids 13 to 15 after it. | `RECORD_PORT_CAPTURE` `LOGICAL_SPE_OBJECT_CAPTURE` |

## `set_spe_transition_notifier`

| Fact | Citation |
| --- | --- |
| The handler of hypercall 64 makes two state checks on the event receive port in r5. | [OFW-4.93 lv1 a:0x2FCDE4-0x2FCE34] |
| The port construct stores the port's word at +136. | [OFW-4.93 lv1 a:0x2E2538-0x2E2540] [OFW-4.93 lv1 a:0x2DF664] |
| The word that the port construct stores at +136 is 0x3298D2. | [OFW-4.93 lv1 a:0x358164] |
| The state check compares the word at +136 with 0x3298D2. | [OFW-4.93 lv1 a:0x358DF4] |
| No other port path stores the word at +136. | a search of the image for stores to +136 of a port |
| The port construct sets the byte at +148 to 1 when the object constructor gives the port its id. | [OFW-4.93 lv1 a:0x2DF680-0x2DF694] |
| Only the port destroy clears the byte at +148, and the destroy also frees the port's id. | [OFW-4.93 lv1 a:0x2E003C-0x2E00F0] |

## The type 1 teardown's regions

| Fact | Citation |
| --- | --- |
| The type 1 teardown tears down the shadow page's region at +416 and the region at +408. | [OFW-4.93 lv1 a:0x315E0C-0x315E24] |
| The type 1 worker gets the shadow page's region from the region constructor at the construct. | [OFW-4.93 lv1 a:0x2FF4EC] [OFW-4.93 lv1 a:0x3159FC-0x315A08] |
| The type 1 teardown tears down the region at +416 through the function at 0x2FF390. | [OFW-4.93 lv1 a:0x2FF390] |
| The type 1 teardown tears down the region at +408 through the function at 0x2FF23C. | [OFW-4.93 lv1 a:0x2FF23C] |

## The handler of construct_logical_spe

| Fact | Citation |
| --- | --- |
| The handler of `construct_logical_spe` starts at this address. | [OFW-4.93 lv1 a:0x31AB6C] |
| The handler gives r3 to r9 and the addresses of six stack slots to the worker. | [OFW-4.93 lv1 a:0x31AC64] |
| The handler copies the six slots to the return slots of r4 to r9 on each path. | [OFW-4.93 lv1 a:0x31AC68-0x31ACA4] |
| The handler returns the worker's r3. | [OFW-4.93 lv1 a:0x31AD08] |
| The vector's entry zeroes the return slots. | [OFW-4.93 lv1 a:0x0C08] |
| The handler keeps r9 in r28. | [OFW-4.93 lv1 a:0x31ABA0] [OFW-4.93 lv1 a:0x31AC30] [OFW-4.93 lv1 a:0x31A3A4] |
| The handler passes its caller's stack cells as the pointers of the type worker. | [OFW-4.93 lv1 a:0x31AC1C-0x31AC64] [OFW-4.93 lv1 a:0x31A360-0x31A3AC] [OFW-4.93 lv1 a:0x31A794-0x31A7EC] [OFW-4.93 lv1 a:0x31A738-0x31A790] |
| The caller copies the cells to a block at r13 - 28544. | [OFW-4.93 lv1 a:0x31AC68-0x31ACA4] |

## The worker of construct_logical_spe

| Fact | Citation |
| --- | --- |
| The worker starts at this address. | [OFW-4.93 lv1 a:0x31A34C] |
| The worker first refuses a page shift in r3 to r7 outside 12 to 61 with `LV1_ILLEGAL_PARAMETER_VALUE`, marked with bit 0 to 4 of the high word for r3 to r7. | [OFW-4.93 lv1 a:0x31A35C-0x31A3E0] [OFW-4.93 lv1 a:0x31A5D4-0x31A634] |
| The worker then refuses a page shift above 48 with `LV1_RESOURCE_SHORTAGE`, zero-extended. | [OFW-4.93 lv1 a:0x31A3E4-0x31A45C] |
| The worker then refuses an r8 that names no virtual address space in the partition's object table with `LV1_NO_ENTRY`, marked with bit 5. | [OFW-4.93 lv1 a:0x31A460-0x31A598] [OFW-4.93 lv1 a:0x31A668-0x31A674] |
| The worker then stores 0 in the slot of r7. | [OFW-4.93 lv1 a:0x31A688-0x31A68C] |
| The worker tests the SPE type in r28. | [OFW-4.93 lv1 a:0x31A684-0x31A6A0] |
| The worker branches to the worker of type 0, type 1 or type 2. | [OFW-4.93 lv1 a:0x31A7EC] [OFW-4.93 lv1 a:0x31A72C] [OFW-4.93 lv1 a:0x31A790] |
| The worker refuses another type with `LV1_ILLEGAL_PARAMETER_VALUE`, marked with bit 6. | [OFW-4.93 lv1 a:0x31A6A4-0x31A6B4] |
| Before the type 1 and type 2 workers, the worker returns a nonzero status of the function at 0x31D7D8. | [OFW-4.93 lv1 a:0x31D7D8] [OFW-4.93 lv1 a:0x31A678-0x31A680] [OFW-4.93 lv1 a:0x31A6B8-0x31A6BC] [OFW-4.93 lv1 a:0x31A730-0x31A734] |
| For type 1, the worker returns `LV1_CONDITION_NOT_SATISFIED`, zero-extended, when a flag of lv1's is 0. | [OFW-4.93 lv1 a:0x31A6C0-0x31A6D0] [OFW-4.93 lv1 a:0x31A7F0-0x31A7F8] |
| The worker gives the type worker the partition, r8, the page shift of r7 and five of the slots. | [OFW-4.93 lv1 a:0x31A6D4-0x31A72C] |

## The id of a new SPE

| Fact | Citation |
| --- | --- |
| The type 0 and type 2 workers call the function at 0x2FB284. | [OFW-4.93 lv1 a:0x2FB7D8] [OFW-4.93 lv1 a:0x318770] |
| The function at 0x2FB284 calls the SPE constructor at 0x2FA614 with the SPE. | [OFW-4.93 lv1 a:0x2FB2A4] [OFW-4.93 lv1 a:0x2FB2BC] |
| The type 1 worker calls the SPE constructor itself. | [OFW-4.93 lv1 a:0x315948] |
| The SPE constructor calls the object constructor. | [OFW-4.93 lv1 a:0x2FA63C-0x2FA650] [OFW-4.93 lv1 a:0x2FA650] |
| The object constructor sets +72 to 0. | [OFW-4.93 lv1 a:0x2CC6D0] |
| The object constructor gives the table's allocator the address of +72. | [OFW-4.93 lv1 a:0x2CC6DC-0x2CC6EC] |
| The allocator writes the id at that address. | [OFW-4.93 lv1 a:0x2CA42C] |
| The type 0 worker stores the id at +72 through the pointer in its r6. | [OFW-4.93 lv1 a:0x2FB784] [OFW-4.93 lv1 a:0x2FBA28-0x2FBA2C] |
| The type 0 worker tests that +168 is 0 before that store. | [OFW-4.93 lv1 a:0x2FBA1C-0x2FBA24] |
| The type 0 worker sets +168 to 1. | [OFW-4.93 lv1 a:0x2FB858-0x2FB860] |
| The type 0 worker's loop over the three 120-byte objects sets +168 back to 0 only when it builds all three. | [OFW-4.93 lv1 a:0x2FB934-0x2FB964] |

## The type 0 and type 2 workers

| Fact | Citation |
| --- | --- |
| The type 0 object is 432 bytes. | [OFW-4.93 lv1 a:0x2FB758] [OFW-4.93 lv1 a:0x2FB7A8] |
| The type 2 object is 488 bytes. | [OFW-4.93 lv1 a:0x3186F0] [OFW-4.93 lv1 a:0x318740] |
| The function at 0x2FECDC makes a 184-byte object for a 512 KB area. | [OFW-4.93 lv1 a:0x2FECF8] [OFW-4.93 lv1 a:0x2FED4C] |
| Each worker keeps the 512 KB area's object at +416. | [OFW-4.93 lv1 a:0x2FB86C-0x2FB874] [OFW-4.93 lv1 a:0x318804-0x31880C] |
| The function at 0x2FF4EC makes a 192-byte object for a second area of 1 << r5 bytes, where r5 is the worker's r5. | [OFW-4.93 lv1 a:0x2FF50C] [OFW-4.93 lv1 a:0x2FB780] [OFW-4.93 lv1 a:0x2FB878] [OFW-4.93 lv1 a:0x318718] [OFW-4.93 lv1 a:0x318810] [OFW-4.93 lv1 a:0x2FF560] |
| Each worker keeps the second area's object at +424. | [OFW-4.93 lv1 a:0x2FB888] [OFW-4.93 lv1 a:0x318820] |
| Each area object holds at +80 the value that the function at 0x2CEC78 returns for the area, the area's address. | [OFW-4.93 lv1 a:0x2FED58-0x2FED80] [OFW-4.93 lv1 a:0x2FF580-0x2FF5B0] [OFW-4.93 lv1 a:0x2CF478] [OFW-4.93 lv1 a:0x2CF4C8] |
| A loop builds three 160-byte objects. | [OFW-4.93 lv1 a:0x2FB8E8] [OFW-4.93 lv1 a:0x31888C] |
| The loop stores the three objects at +120, +128 and +136. | [OFW-4.93 lv1 a:0x2FB94C-0x2FB968] [OFW-4.93 lv1 a:0x3188F0-0x31890C] |
| Each 160-byte object holds a child object of 120 bytes for type 0 and of 152 bytes for type 2. | [OFW-4.93 lv1 a:0x2FB8BC] [OFW-4.93 lv1 a:0x318854] |
| The type 0 worker constructs each 160-byte object as an irq outlet. | [OFW-4.93 lv1 a:0x2FB90C] |
| The type 0 worker's loop makes one outlet for each class, in class order, with the outlet constructor. | [OFW-4.93 lv1 a:0x2FB8E8-0x2FB90C] |
| On success, a worker writes the id (+72) through r6, the 512 KB area's address through r7, that address + 0x40000 through r9, that address + 0x60000 through r8, and the second area's address through r10. | [OFW-4.93 lv1 a:0x2FBA28-0x2FBA2C] [OFW-4.93 lv1 a:0x2FBAB0-0x2FBADC] [OFW-4.93 lv1 a:0x318A60-0x318A90] |
| The failure paths of both workers return 0xFFFFFFFE. | [OFW-4.93 lv1 a:0x2FB97C-0x2FB984] [OFW-4.93 lv1 a:0x318920-0x318928] |
| On the console, a type 0 call returns the area + 0x60000 in r4, the area + 0x40000 in r5, the area in r6, 0 in r7, the second area in r8 and the id in r9. | `LOGICAL_SPE_TYPE_0_CAPTURE` |

## The type 1 worker

| Fact | Citation |
| --- | --- |
| The type 1 worker starts at this address. | [OFW-4.93 lv1 a:0x31588C] |
| The worker returns `LV1_DENIED_BY_POLICY`, zero-extended, when a flag of lv1's is 0. | [OFW-4.93 lv1 a:0x3158F8-0x315904] [OFW-4.93 lv1 a:0x315BF8-0x315C04] |
| The worker allocates a 592-byte SPE object. | [OFW-4.93 lv1 a:0x31590C-0x315924] |
| The worker creates the SPE's area, a region of `LOGICAL_SPE_AREA_SIZE` bytes in 4 KB pages. | [OFW-4.93 lv1 a:0x3159EC] [OFW-4.93 lv1 a:0x2FED4C-0x2FED58] |
| The worker creates the shadow page, a region of 2^p bytes in 2^p-byte pages, where p is the page shift of r7. | [OFW-4.93 lv1 a:0x3159F8-0x3159FC] [OFW-4.93 lv1 a:0x2FF554-0x2FF580] |
| The worker writes the area's address plus `LOGICAL_SPE_PRIV2_OFFSET` in the slot of r4, the area's address plus `LOGICAL_SPE_PROBLEM_OFFSET` in the slot of r5, the area's address in the slot of r6, the shadow page's address in the slot of r8 and the object's id in the slot of r9, and returns 0. | [OFW-4.93 lv1 a:0x315CB0-0x315CE4] [OFW-4.93 lv1 a:0x315D3C] |
| The worker returns `LV1_RESOURCE_SHORTAGE`, zero-extended, for a failed allocation. | [OFW-4.93 lv1 a:0x315B28-0x315B30] |
| The worker returns `LV1_RESOURCE_SHORTAGE` for a nonzero status of the constructor. | [OFW-4.93 lv1 a:0x3159D4-0x3159E4] |
| The worker returns `LV1_RESOURCE_SHORTAGE` for a region that lv1 cannot create. | [OFW-4.93 lv1 a:0x315A00-0x315A14] [OFW-4.93 lv1 a:0x315C14-0x315C1C] |

## The state words of a new SPE

| Fact | Citation |
| --- | --- |
| The function at 0x2FB284 gives its r6 and r7 to the SPE constructor at 0x2FA614. | [OFW-4.93 lv1 a:0x2FB294-0x2FB2BC] |
| The SPE constructor stores its r7 at +192 and its r8 at +184. | [OFW-4.93 lv1 a:0x2FA638-0x2FA6B4] [OFW-4.93 lv1 a:0x2FA638] [OFW-4.93 lv1 a:0x2FA64C] [OFW-4.93 lv1 a:0x2FA6AC-0x2FA6B4] |

## The regions of a type 1 SPE

| Fact | Citation |
| --- | --- |
| Both regions take their address from the region function, with the partition's region context. | [OFW-4.93 lv1 a:0x2CEC78] [OFW-4.93 lv1 a:0x2FED24-0x2FED48] [OFW-4.93 lv1 a:0x2FF540-0x2FF56C] |
| `allocate_memory` uses the same function and context. | [OFW-4.93 lv1 a:0x2DEA68-0x2DEA94] |
| The region function takes the size exponent of the region. | [OFW-4.93 lv1 a:0x2CED34-0x2CED48] |
| The region function increments the context's counter. | [OFW-4.93 lv1 a:0x2CED84-0x2CED94] |
| The region function encodes the old value of the counter in the address. | [OFW-4.93 lv1 a:0x2CED98-0x2CEDA8] |
| The region function repeats with the next value while the partition holds a region at that address. | [OFW-4.93 lv1 a:0x2CEDE4-0x2CEDEC] |

## The shadow page

| Fact | Citation |
| --- | --- |
| The page allocator fills the shadow page's backing page with zeros. | [OFW-4.93 lv1 a:0x2FF5C4] [OFW-4.93 lv1 a:0x2C14F8-0x2C1508] |
| The region keeps the backing page's real address at +168. | [OFW-4.93 lv1 a:0x2FF5D8] |
| The type 1 worker then writes 0 to the fields of Linux `struct spe_shadow`. | [OFW-4.93 lv1 a:0x315A1C-0x315A2C] [OFW-4.93 lv1 a:0x2FC250-0x2FC2EC] |

## The translation of a shadow page

| Fact | Citation |
| --- | --- |
| `write_htab_entry` finds the region that holds an entry's page in the partition's regions. | [OFW-4.93 lv1 a:0x2D2510] [OFW-4.93 lv1 a:0x2D2614-0x2D262C] |
| The handler then asks the region's class for the real address. | [OFW-4.93 lv1 a:0x2D3084-0x2D30C4] |
| The class of the shadow page translates at 0x2FF754. | [OFW-4.93 lv1 a:0x2FF5B4-0x2FF5B8] [OFW-4.93 lv1 a:0x2FF754] |
| The translation first checks a byte of the region that the region constructor sets to 0. | [OFW-4.93 lv1 a:0x2FF384-0x2FF38C] [OFW-4.93 lv1 a:0x2CF4FC] |
| The translation then compares the shadow page's shift at +184 with the page's. | [OFW-4.93 lv1 a:0x2FF7C0-0x2FF7D8] |
| A page larger than the shadow page gets the code 0x997997D2B58E3C02. | [OFW-4.93 lv1 a:0x2FF824] |
| The handler gives `WRITE_HTAB_SHADOW_PAGE_SIZE_R3` for the code 0x997997D2B58E3C02. | [OFW-4.93 lv1 a:0x2ED5C4-0x2ED5DC] [OFW-4.93 lv1 a:0x2ED60C-0x2ED618] |
| The translation then tests the writer's read only flag. | [OFW-4.93 lv1 a:0x2FF7C4] [OFW-4.93 lv1 a:0x2FF7E0] |
| A flag of 0 gets the code 0x997997D2B58E3C03. | [OFW-4.93 lv1 a:0x2FF82C-0x2FF838] |
| The handler gives `WRITE_HTAB_SHADOW_WRITABLE_R3` for the code 0x997997D2B58E3C03. | [OFW-4.93 lv1 a:0x2ED5E0-0x2ED604] |
| The real address is the backing page's address plus the page's offset in the region. | [OFW-4.93 lv1 a:0x2FF7E4-0x2FF7F0] |
| The writer searches for a duplicate entry before it translates. | [OFW-4.93 lv1 a:0x2D2F20-0x2D3038] |

## A dead SPE region

| Fact | Citation |
| --- | --- |
| The teardown of each region of a type 1 SPE calls the function at 0x2D0778. | [OFW-4.93 lv1 a:0x2FF310] [OFW-4.93 lv1 a:0x2FF454] |
| The function at 0x2D0778 kills a live region with the function at 0x2D066C. | [OFW-4.93 lv1 a:0x2D07A0-0x2D07D0] [OFW-4.93 lv1 a:0x2D0824] |
| The function at 0x2D066C sets the dead byte at +164 to 1. | [OFW-4.93 lv1 a:0x2D06C4] |
| The function at 0x2D066C does not kill a region whose dead byte is already 1. | [OFW-4.93 lv1 a:0x2D068C-0x2D0694] |
| The writer's region lookup returns the code 0x997997D2B58E3C01 for a cached entry that holds no region. | [OFW-4.93 lv1 a:0x2D25A4-0x2D25AC] [OFW-4.93 lv1 a:0x2D2704-0x2D2718] |
| The map read returns 0 for a map entry that holds no region or a dead region, and the lookup then returns the same code. | [OFW-4.93 lv1 a:0x2CE614-0x2CE62C] [OFW-4.93 lv1 a:0x2CE6AC-0x2CE6DC] [OFW-4.93 lv1 a:0x2D262C-0x2D2638] [OFW-4.93 lv1 a:0x2D26E4-0x2D26FC] |
| The translation of each region class calls the live check first, and returns the same code for a dead region. | [OFW-4.93 lv1 a:0x2FF78C-0x2FF7B8] [OFW-4.93 lv1 a:0x2FF81C] [OFW-4.93 lv1 a:0x2FF15C-0x2FF198] |
| The live check returns the byte at +164 xor 1. | [OFW-4.93 lv1 a:0x2FF384-0x2FF38C] [OFW-4.93 lv1 a:0x2FECD0-0x2FECD8] |
| The live check is slot +16 of the method table that holds each translation at slot +24. | [OFW-4.93 lv1 a:0x3628D8-0x3628E7] [OFW-4.93 lv1 a:0x362928-0x362937] |
| The handler gives `WRITE_HTAB_DEAD_SPE_REGION_R3` for the code 0x997997D2B58E3C01. | [OFW-4.93 lv1 a:0x2ED55C-0x2ED574] [OFW-4.93 lv1 a:0x2ED5FC-0x2ED604] |
| The writer's large page checks run before the region lookup. | [OFW-4.93 lv1 a:0x2D36EC] [OFW-4.93 lv1 a:0x2D38D8-0x2D3938] |

## The irq outlets of a type 1 SPE

| Fact | Citation |
| --- | --- |
| The type 1 worker gives the SPE one irq outlet for each interrupt class from 0 to 2. | [OFW-4.93 lv1 a:0x315A38-0x315AE8] |
| For each class, the worker allocates a 160-byte object and constructs it as an outlet. | [OFW-4.93 lv1 a:0x315A84-0x315AAC] |
| The outlet constructor calls the event receive port constructor. | [OFW-4.93 lv1 a:0x2FF934] [OFW-4.93 lv1 a:0x2FF954] |
| The worker stores the outlets of classes 0, 1 and 2 at +120, +128 and +136 of the SPE. | [OFW-4.93 lv1 a:0x315AEC-0x315B10] |

## An irq outlet in connect_irq_plug_ext

| Fact | Citation |
| --- | --- |
| The outlet constructor gives the port constructor its own r3 to r5. | [OFW-4.93 lv1 a:0x2FF934-0x2FF954] |
| The handler of `connect_irq_plug_ext` compares the class word with the class in the TOC slot at r2 - 7072. | [OFW-4.93 lv1 a:0x2EA18C-0x2EA198] |
| The TOC slots at r2 - 7072 and r2 - 8032 hold the same class. | [OFW-4.93 lv1 a:0x358498] [OFW-4.93 lv1 a:0x3580D8] |
| The port constructor sets +148 to 1 when the object constructor writes no status. | [OFW-4.93 lv1 a:0x2DF668-0x2DF694] |
| The type 1 worker gives the port constructor a status slot of 0, and continues only when the slot is still 0. | [OFW-4.93 lv1 a:0x315A7C-0x315A8C] [OFW-4.93 lv1 a:0x315ABC-0x315ACC] |
| After the port constructor, the outlet constructor writes only +0 and +152 of the outlet. | [OFW-4.93 lv1 a:0x2FF958-0x2FF968] |
| The function that the outlet constructor calls next links the outlet to the 152-byte object through the list at +104 of the outlet. | [OFW-4.93 lv1 a:0x2CB224] [OFW-4.93 lv1 a:0x2CB274-0x2CB2A4] |
| The type 1 worker puts each outlet, and then the SPE, in the partition's object table. | [OFW-4.93 lv1 a:0x315C90-0x315CAC] |
| The function stores an object in the slot that its id at +72 names. | [OFW-4.93 lv1 a:0x2CB6B8-0x2CB758] |

## The worker of get_spe_irq_outlet

| Fact | Citation |
| --- | --- |
| The handler gives r3, r4 and the address of a stack slot to the worker. | [OFW-4.93 lv1 a:0x2FC968] [OFW-4.93 lv1 a:0x2FC9F0-0x2FC9FC] |
| The handler then copies the slot to the return slot of r4 and returns the worker's r3. | [OFW-4.93 lv1 a:0x2FCA00-0x2FCA14] [OFW-4.93 lv1 a:0x2FCA78] |
| The vector's entry zeroes the return slots. | [OFW-4.93 lv1 a:0x0C08] |
| The worker first refuses a class above 2 with `LV1_ILLEGAL_PARAMETER_VALUE`, marked with bit 1 of the high word for r4. | [OFW-4.93 lv1 a:0x2FC738] [OFW-4.93 lv1 a:0x2FC764] [OFW-4.93 lv1 a:0x2FC8F8-0x2FC908] |
| The worker then looks up r3 in the partition's object table, and checks that the object's class word at +48 is the SPE class in the TOC slot at r2 - 4704. | [OFW-4.93 lv1 a:0x2FC768-0x2FC88C] |
| A failed check returns `LV1_NO_ENTRY`, marked with bit 0 for r3. | [OFW-4.93 lv1 a:0x2FC890-0x2FC89C] |
| The worker then calls the method in the TOC slot at r2 - 4696 on the SPE. | [OFW-4.93 lv1 a:0x2FC90C-0x2FC964] |
| The TOC slot at r2 - 4696 holds the function descriptor of the method at 0x2FA588. | [OFW-4.93 lv1 a:0x34AAF0] [OFW-4.93 lv1 a:0x2FA588] |
| The call function takes the SPE's lock at +216. | [OFW-4.93 lv1 a:0x2F999C] [OFW-4.93 lv1 a:0x2F99A4-0x2F9A94] |
| The call function calls the method when the bits of `SPE_CALL_BUSY_BITS` in the doubleword at +184 are 0, and returns the method's r3. | [OFW-4.93 lv1 a:0x2F9A98-0x2F9AE8] |
| The type 1 worker sets the doubleword at +184 to `LOGICAL_SPE_TYPE_1_FLAGS`. | [OFW-4.93 lv1 a:0x315928-0x315948] [OFW-4.93 lv1 a:0x2FA6AC] |
| The method stores the id at +72 of the class's outlet in the slot, and returns 0. | [OFW-4.93 lv1 a:0x2FA588-0x2FA5A0] |

## The worker of set_spe_transition_notifier

| Fact | Citation |
| --- | --- |
| The handler gives r3, r4 and r5 to the worker. | [OFW-4.93 lv1 a:0x2FCF68] [OFW-4.93 lv1 a:0x2FCFF8-0x2FD004] |
| The handler returns the worker's r3, and writes no return slot. | [OFW-4.93 lv1 a:0x2FD070] |
| The vector's entry zeroes the return slots. | [OFW-4.93 lv1 a:0x0C08] |
| The worker starts at this address. | [OFW-4.93 lv1 a:0x2FCA94] |
| The worker first looks up r3 in the partition's object table, and checks that the object's class word at +48 is the SPE class in the TOC slot at r2 - 4704. | [OFW-4.93 lv1 a:0x2FCAC0-0x2FCBE0] [OFW-4.93 lv1 a:0x2FCBD4-0x2FCBE0] |
| A failed check returns `LV1_NO_ENTRY`, marked with bit 0 for r3. | [OFW-4.93 lv1 a:0x2FCBE4-0x2FCBF0] |
| When r5 is 0, the worker calls the method with no port and a mask of 0, and does not read r4. | [OFW-4.93 lv1 a:0x2FCC58-0x2FCC5C] [OFW-4.93 lv1 a:0x2FCF38-0x2FCF64] |
| Otherwise the worker looks up r5 in the object table, and checks its class word at +48, its word at +136 and its byte at +148. | [OFW-4.93 lv1 a:0x2FCC60-0x2FCE98] |
| The class word must be the port class in the TOC slot at r2 - 4688. | [OFW-4.93 lv1 a:0x2FCD68-0x2FCD74] |
| The byte at +148 must not be 0. | [OFW-4.93 lv1 a:0x2FCDE4-0x2FCE0C] |
| The doubleword at +136 must be the word in the TOC slot at r2 - 4680. | [OFW-4.93 lv1 a:0x2FCE28-0x2FCE34] |
| A failed check of r5 returns `LV1_NO_ENTRY`, marked with bit 2 for r5. | [OFW-4.93 lv1 a:0x2FCD78-0x2FCD88] |
| The worker then calls the method with the port and with r4 as the mask, and returns the method's r3. | [OFW-4.93 lv1 a:0x2FCE9C-0x2FCEC4] |
| The TOC slot at r2 - 4672 holds the function descriptor of the method at 0x2FA4E8. | [OFW-4.93 lv1 a:0x34AAD8] [OFW-4.93 lv1 a:0x2FA4E8] |

## The objects that the transition notifier accepts

| Fact | Citation |
| --- | --- |
| The port constructor gives the object constructor the class in the TOC slot at r2 - 8032. | [OFW-4.93 lv1 a:0x2DF61C] [OFW-4.93 lv1 a:0x2CC6A8] |
| The TOC slots at r2 - 8032 and r2 - 4688 hold the same class. | [OFW-4.93 lv1 a:0x3580D8] [OFW-4.93 lv1 a:0x358DE8] |
| The port constructor stores its r6 at +136. | [OFW-4.93 lv1 a:0x2DF664] |
| The function of hypercall 18 gives the port constructor the word in the TOC slot at r2 - 7896. | [OFW-4.93 lv1 a:0x2E2538] |
| The TOC slots at r2 - 7896 and r2 - 4680 hold the same word. | [OFW-4.93 lv1 a:0x358160] [OFW-4.93 lv1 a:0x358DF0] |
| The outlet constructor gives the port constructor the word in the TOC slot at r2 - 4472. | [OFW-4.93 lv1 a:0x2FF94C] |
| The TOC slot at r2 - 4472 holds a word other than the port's word. | [OFW-4.93 lv1 a:0x358EC0] |

## The transition notifier method

| Fact | Citation |
| --- | --- |
| The method refuses a mask bit that is not set in the doubleword at +160 of the SPE with `LV1_ILLEGAL_PARAMETER_VALUE`, marked with bit 1 for r4. | [OFW-4.93 lv1 a:0x2FA4FC-0x2FA52C] |
| The method then adds a reference to a new port other than 0, stores the port at +144, and removes a reference from the old port at +144 when that port is not 0. | [OFW-4.93 lv1 a:0x2FA530-0x2FA548] [OFW-4.93 lv1 a:0x2FA570-0x2FA584] |
| The reference count is the word at +8 of the port. | [OFW-4.93 lv1 a:0x2BED58-0x2BED6C] [OFW-4.93 lv1 a:0x2BEE78-0x2BEE8C] |
| The method then stores the mask at +152 of the SPE, and returns 0. | [OFW-4.93 lv1 a:0x2FA54C-0x2FA550] |
| The SPE constructor sets +144, +152 and +160 to 0. | [OFW-4.93 lv1 a:0x2FA680-0x2FA688] |
| A call with no port and the mask 0 stores 0 at +144 and +152, and removes a reference from the port of an earlier call. | [OFW-4.93 lv1 a:0x2FA530-0x2FA550] |

## The worker of logical_spu_set_run_timeout

| Fact | Citation |
| --- | --- |
| The handler gives r3 and r4 to the worker. | [OFW-4.93 lv1 a:0x31BD54] [OFW-4.93 lv1 a:0x31BDDC-0x31BDE4] |
| The handler returns the worker's r3, and writes no return slot. | [OFW-4.93 lv1 a:0x31BE50] [OFW-4.93 lv1 a:0x31BD54-0x31BE50] |
| The vector's entry zeroes the return slots. | [OFW-4.93 lv1 a:0x0C08] |
| The worker starts at this address. | [OFW-4.93 lv1 a:0x31BAF0] |
| The worker first calls the function at 0x31D7D8 with the calling partition and 1, and returns a nonzero status. | [OFW-4.93 lv1 a:0x31D7D8] [OFW-4.93 lv1 a:0x31BB10-0x31BB2C] |
| The worker then returns `LV1_CONDITION_NOT_SATISFIED`, zero-extended, when a flag of lv1's is 0. | [OFW-4.93 lv1 a:0x31BB30-0x31BB40] [OFW-4.93 lv1 a:0x31BCC4-0x31BCD0] |
| The worker then looks up r3 in the partition's object table, and checks that the class word at +48 is the SPE class in the TOC slot at r2 - 128 and that the doubleword at +192 is `LOGICAL_SPE_TYPE_1_STATE`. | [OFW-4.93 lv1 a:0x31BB44-0x31BD0C] |
| The class check compares the class doubleword at +48 with the class in the worker's TOC slot. | [OFW-4.93 lv1 a:0x31BC50-0x31BC5C] |
| A failed check returns `LV1_NO_ENTRY`, marked with bit 0 for r3. | [OFW-4.93 lv1 a:0x31BC60-0x31BC6C] |
| The worker then gives r4 to the method in the TOC slot at r2 - 80 through the call function at 0x31A028, and returns the method's r3. | [OFW-4.93 lv1 a:0x31A028] [OFW-4.93 lv1 a:0x31BD18-0x31BD50] |
| The TOC slot at r2 - 80 holds the function descriptor of the method at 0x315688. | [OFW-4.93 lv1 a:0x351348] [OFW-4.93 lv1 a:0x315688] |

## The run timeout of a type 1 SPE

| Fact | Citation |
| --- | --- |
| On the type 1 path, the worker of `construct_logical_spe` makes the same call of the function at 0x31D7D8. | [OFW-4.93 lv1 a:0x31A34C] [OFW-4.93 lv1 a:0x31A678-0x31A680] |
| On the type 1 path, the worker of `construct_logical_spe` tests the same flag. | [OFW-4.93 lv1 a:0x31A6C0-0x31A6D0] |
| The SPE constructor gives the object constructor the class in the TOC slot at r2 - 5008. | [OFW-4.93 lv1 a:0x2FA634] [OFW-4.93 lv1 a:0x2FA650] |
| The object constructor stores the class at +48. | [OFW-4.93 lv1 a:0x2CC6A8] |
| The TOC slots at r2 - 5008 and r2 - 128 hold the same class. | [OFW-4.93 lv1 a:0x358CA8] [OFW-4.93 lv1 a:0x359FB8] |
| The descriptors of the run timeout handler and of the `get_spe_irq_outlet` method give the same TOC, 0x35A038. | [OFW-4.93 lv1 a:0x351C6C] [OFW-4.93 lv1 a:0x34AAFC] |
| The call function at 0x31A028 takes the SPE's lock at +216. | [OFW-4.93 lv1 a:0x31A030-0x31A118] |
| When the bits of `SPE_CALL_BUSY_BITS` at +184 are 0, the call function calls the method and returns the method's r3. | [OFW-4.93 lv1 a:0x31A11C-0x31A18C] |
| When `DESTRUCT_LOGICAL_SPE_BUSY_BIT` is set, the call function returns `LV1_NO_ENTRY`, marked with bit 0 for r3. | [OFW-4.93 lv1 a:0x31A1F0-0x31A200] [OFW-4.93 lv1 a:0x31A338-0x31A344] |
| Otherwise the call function waits until bit 0x0000002000000000 is clear, and reads +184 again. | [OFW-4.93 lv1 a:0x31A240-0x31A334] |
| The method returns `LV1_WRONG_STATE`, marked with bit 0 for r3, for a doubleword at +184 other than `LOGICAL_SPE_TYPE_1_FLAGS`. | [OFW-4.93 lv1 a:0x315688-0x3156AC] |
| The method then stores r4 at +584 of the SPE, and returns 0. | [OFW-4.93 lv1 a:0x3156B0-0x3156B8] |
| The type 1 worker sets +584 to 0. | [OFW-4.93 lv1 a:0x315908] [OFW-4.93 lv1 a:0x315958] |
| The start step of the SPE reads +584. | [OFW-4.93 lv1 a:0x3165B8-0x3165C0] |
| When +584 is not 0, the start step adds it to the time base, and arms a timer for that deadline. | [OFW-4.93 lv1 a:0x3165C4-0x316604] |

## The handler of enable_logical_spe

| Fact | Citation |
| --- | --- |
| The handler first looks up r3 in the partition's object table. | [OFW-4.93 lv1 a:0x2FD394] [OFW-4.93 lv1 a:0x2FD420-0x2FD534] |
| The handler then checks that the class doubleword at +48 is the SPE class in the TOC slot at r2 - 4704. | [OFW-4.93 lv1 a:0x2FD538-0x2FD544] |
| The TOC slots at r2 - 4704 and r2 - 5008 hold the same value. | [OFW-4.93 lv1 a:0x358DD8-0x358DDC] [OFW-4.93 lv1 a:0x358CA8-0x358CAC] |
| The handler then checks that the doubleword at +192 of the SPE is `ENABLE_LOGICAL_SPE_STATE`. | [OFW-4.93 lv1 a:0x2FD63C-0x2FD64C] |
| The handler then gives r4 to the method in the TOC slot at r2 - 4656, and returns the method's r3. | [OFW-4.93 lv1 a:0x2FD658-0x2FD67C] |
| The handler returns the r3 that it builds in r31, and writes no return slot. | [OFW-4.93 lv1 a:0x2FD5BC] |
| The vector's entry zeroes the return slots. | [OFW-4.93 lv1 a:0x0C08] |

## The handler of destruct_logical_spe

| Fact | Citation |
| --- | --- |
| The handler calls the worker at 0x2FD684. | [OFW-4.93 lv1 a:0x2FD878] [OFW-4.93 lv1 a:0x2FD684] |
| The worker first looks up r3 in the partition's object table. | [OFW-4.93 lv1 a:0x2FD6A4-0x2FD7A8] |
| The worker then checks that the class doubleword at +48 is the SPE class in the TOC slot at r2 - 4704. | [OFW-4.93 lv1 a:0x2FD7B4-0x2FD7C0] |
| The worker then gives the destroy method at 0x2FB018 to the lock helper at 0x2F999C, which takes the SPE's lock and returns the method's r3. | [OFW-4.93 lv1 a:0x2FB018] [OFW-4.93 lv1 a:0x2F999C] [OFW-4.93 lv1 a:0x2FD840-0x2FD874] [OFW-4.93 lv1 a:0x2F9AB0-0x2F9B44] |
| The destroy method returns 0. | [OFW-4.93 lv1 a:0x2FB018-0x2FB1C0] |
| The type 1 teardown clears the SPE's transition notifier and drops its port reference. | [OFW-4.93 lv1 a:0x315D7C] [OFW-4.93 lv1 a:0x315DD0-0x315DE4] |
| The destroy method destroys the SPE's three irq outlets with the function of hypercall 121. | [OFW-4.93 lv1 a:0x2FB17C-0x2FB194] |
| The destroy method drops the reference at +176. | [OFW-4.93 lv1 a:0x2FB150-0x2FB164] |
| The type 1 teardown passes the objects at +408 and +416 to two functions, and clears both slots. | [OFW-4.93 lv1 a:0x315E0C-0x315E40] |
| When the object at +104 is not 0, the type 1 teardown passes it to two more functions, and then calls a third with 1. | [OFW-4.93 lv1 a:0x315E0C-0x315E40] |
| The type 1 worker builds the region at +408. | [OFW-4.93 lv1 a:0x3159EC-0x3159F4] |
| The type 1 worker builds the region at +416. | [OFW-4.93 lv1 a:0x3159FC-0x315A08] |
| The teardown of +416 passes the region's doublewords at +176 and +168 to a function that no read covers. | [OFW-4.93 lv1 a:0x2FF45C-0x2FF46C] |
| The handler writes no return slot, and the vector's entry zeroes the return slots. | [OFW-4.93 lv1 a:0x0C08] |

## The worker of set_spe_interrupt_mask

| Fact | Citation |
| --- | --- |
| The handler gives r3, r4 and r5 to the worker. | [OFW-4.93 lv1 a:0x2FE570] [OFW-4.93 lv1 a:0x2FE600-0x2FE60C] |
| The handler returns the worker's r3, and writes no return slot. | [OFW-4.93 lv1 a:0x2FE614] [OFW-4.93 lv1 a:0x2FE678] [OFW-4.93 lv1 a:0x2FE570-0x2FE694] |
| The vector's entry zeroes the return slots. | [OFW-4.93 lv1 a:0x0C08] |
| The worker starts at this address and first refuses a class above 2. | [OFW-4.93 lv1 a:0x2FE340] [OFW-4.93 lv1 a:0x2FE36C] [OFW-4.93 lv1 a:0x2FE500-0x2FE510] |
| The worker then looks up r3 in the partition's object table, and checks that the object's class word at +48 is the SPE class in the TOC slot at r2 - 4704. | [OFW-4.93 lv1 a:0x2FE370-0x2FE494] |
| A failed check returns `SET_SPE_INTERRUPT_MASK_NO_ENTRY_R3`. | [OFW-4.93 lv1 a:0x2FE498-0x2FE4A4] |
| The worker then gives r4 and r5 to the method in the TOC slot at r2 - 4616 through the call function of `get_spe_irq_outlet`, and returns the method's r3. | [OFW-4.93 lv1 a:0x2FE530-0x2FE56C] |
| The TOC slot at r2 - 4616 holds the function descriptor of the method at 0x2FA23C. | [OFW-4.93 lv1 a:0x34AA78] [OFW-4.93 lv1 a:0x2FA23C] |
| The call function gives the method the SPE, r4 and r5. | [OFW-4.93 lv1 a:0x2F9AAC-0x2F9AE8] |

## The interrupt mask method

| Fact | Citation |
| --- | --- |
| The method takes the outlet of the class from +120 + 8 x class of the SPE. | [OFW-4.93 lv1 a:0x2FA23C-0x2FA254] |
| The method ANDs r5 with the class's entry of `SPE_INTERRUPT_CLASS_MASKS`. | [OFW-4.93 lv1 a:0x2FA24C-0x2FA25C] |
| The method gives the result to the method at +48 of the class of the outlet's interrupt object at +152. | [OFW-4.93 lv1 a:0x2FA260-0x2FA27C] |
| A nonzero return gives `LV1_WRONG_STATE`, marked with bit 0 for r3. Otherwise the method returns 0. | [OFW-4.93 lv1 a:0x2FA280-0x2FA2AC] |

## The interrupt object of an irq outlet

| Fact | Citation |
| --- | --- |
| The type 1 worker makes a 152-byte interrupt object before each outlet. | [OFW-4.93 lv1 a:0x315A40-0x315A70] |
| The worker gives the object to the outlet constructor, which stores it at +152 of the outlet. | [OFW-4.93 lv1 a:0x315AA4-0x315AAC] [OFW-4.93 lv1 a:0x2FF968] |
| The object's constructor starts at this address. | [OFW-4.93 lv1 a:0x3192C0] |
| The base constructor stores the address of the SPE's record at +224 at +88, the class at +96 and 0 at +112. | [OFW-4.93 lv1 a:0x2FC370] [OFW-4.93 lv1 a:0x2FC3A8-0x2FC3B8] |
| The type 1 worker keeps that address at +112 of the SPE, and gives it as r4. | [OFW-4.93 lv1 a:0x315A18] [OFW-4.93 lv1 a:0x315A34] [OFW-4.93 lv1 a:0x315A5C] |
| The constructor stores at +0 the class in the TOC slot at r2 - 344. | [OFW-4.93 lv1 a:0x3192F0-0x3192F8] [OFW-4.93 lv1 a:0x359EE0] |
| The type 1 worker gives the constructor the word 0 in r7 for the interrupt objects of classes 0 and 1. | [OFW-4.93 lv1 a:0x315A64-0x315A70] |
| For the interrupt object of class 2, the type 1 worker gives the constructor the word of the TOC slot at r2 - 488 in r7. | [OFW-4.93 lv1 a:0x315BE8-0x315BF0] [OFW-4.93 lv1 a:0x359E54] |
| The constructor stores its r7 at +136 of the interrupt object. | [OFW-4.93 lv1 a:0x3192E4] [OFW-4.93 lv1 a:0x319310] |
| The class's entry at +48 holds the function descriptor of the mask method at 0x3198F4. | [OFW-4.93 lv1 a:0x363D28] [OFW-4.93 lv1 a:0x3519D8] [OFW-4.93 lv1 a:0x3198F4] |
| The mask method takes the lock at +48 of the object. | [OFW-4.93 lv1 a:0x3198FC-0x319948] |
| The mask method then reads the doubleword at +0 of the SPE's record at +224. | [OFW-4.93 lv1 a:0x31994C-0x319958] |
| For a doubleword of 0, the mask method stores the mask at +112 of the object, and returns 0. | [OFW-4.93 lv1 a:0x3199F4-0x3199F8] |
| For another doubleword, which is a physical SPU's record, a failed check of that record returns 1. | [OFW-4.93 lv1 a:0x31995C-0x319974] |
| Otherwise the mask method stores the mask at +112 of the object and at +0x100 + 8 x class of the address at +16 of the record, and returns 0. | [OFW-4.93 lv1 a:0x319978-0x319990] |
| The interrupt mask registers of classes 0 to 2 are at 0x100, 0x108 and 0x110 of an SPE's privilege 1 area. | [CBEA p:270] [CBEA p:271] [CBEA p:272] |
| The type 1 worker gives the SPE's record at +224 to the function at 0x2FC250, through the branch at 0x319BD8 that its call targets. | [OFW-4.93 lv1 a:0x2FC250] [OFW-4.93 lv1 a:0x315A18-0x315A2C] [OFW-4.93 lv1 a:0x319BD8] |
| The function at 0x2FC250 stores 0 at +0 of the record. | [OFW-4.93 lv1 a:0x2FC284] |

## The worker of clear_spe_interrupt_status

| Fact | Citation |
| --- | --- |
| The handler gives r3 to r6 to the worker. | [OFW-4.93 lv1 a:0x2FE208] [OFW-4.93 lv1 a:0x2FE2A0-0x2FE2B0] |
| The worker checks that the class in r4 is 2 or less before it reads r3. | [OFW-4.93 lv1 a:0x2FDFC8] [OFW-4.93 lv1 a:0x2FDFFC] |
| The worker then looks up r3 in the partition's object table, and checks that the object's class doubleword at +48 is the SPE class in the TOC slot at r2 - 4704. | [OFW-4.93 lv1 a:0x2FE000-0x2FE124] |
| The worker then gives the clear method in the TOC slot at r2 - 4624 to the lock helper of hypercall 54, which takes the SPE's lock and returns the method's r3. | [OFW-4.93 lv1 a:0x2FE1C4-0x2FE204] |
| The method returns 0 on each path. | [OFW-4.93 lv1 a:0x2FA2B0] [OFW-4.93 lv1 a:0x2FA314-0x2FA324] |
| The method gives r5, ANDed with the class's entry of `SPE_INTERRUPT_CLASS_MASKS`, to the class's interrupt object. | [OFW-4.93 lv1 a:0x2FA2E4-0x2FA310] |
| Before that, for class 1 with bit 0x2 of r5 set, the method stores r6 ANDed with 0x4E40_0000 at +1552 of the objects that the SPE's +112 leads to. | [OFW-4.93 lv1 a:0x2FA2DC-0x2FA2E0] [OFW-4.93 lv1 a:0x2FA328-0x2FA358] |
| The handler writes no return slot, and the vector's entry zeroes the return slots. | [OFW-4.93 lv1 a:0x0C08] |

## The start method of a type 1 SPE

| Fact | Citation |
| --- | --- |
| The start method acts only on an SPE that holds `LOGICAL_SPE_TYPE_1_FLAGS`. | [OFW-4.93 lv1 a:0x3156CC-0x315710] |
| The start method copies the 72-byte request to +424. | [OFW-4.93 lv1 a:0x315760-0x315768] |
| The start method puts the SPE on a run list of the SPE scheduler. | [OFW-4.93 lv1 a:0x317B24-0x317B40] |
| A request of kind 1 to 3 goes on the first list. | [OFW-4.93 lv1 a:0x31576C-0x315794] |
| A request of kind 0 goes on the second list. | [OFW-4.93 lv1 a:0x31582C-0x315854] |
| A request of another kind goes on no list. | [OFW-4.93 lv1 a:0x315778-0x315780] |
| The start method then gives `LOGICAL_SPE_TYPE_1_STARTED_FLAGS` to the writer of +184, which stores it. | [OFW-4.93 lv1 a:0x3157A4-0x3157B8] [OFW-4.93 lv1 a:0x2F9738-0x2F9740] |
| The start method then calls the scheduler. | [OFW-4.93 lv1 a:0x31580C] |
| Only the start method adds an SPE to the scheduler's two run lists. | [OFW-4.93 lv1 a:0x315794] [OFW-4.93 lv1 a:0x315854] [OFW-4.93 lv1 a:0x317A08-0x317B50] |

## The 4.93 kernel's calls of construct_logical_spe

| Fact | Citation |
| --- | --- |
| The kernel's type 1 call is the `sc` at this address. | [OFW-4.93 lv2_kernel a:0x800000000004f188] |
| The kernel keeps the outlet ids that `get_spe_irq_outlet` returns for classes 0 to 2 of the type 1 SPE. | [OFW-4.93 lv2_kernel a:0x800000000004f1e4-0x800000000004f210] |
| One `sc` makes the boot's six type 0 calls in a loop. | [OFW-4.93 lv2_kernel a:0x8000000000038794-0x80000000000387c8] |
| The kernel gets the outlet ids of each type 0 SPE with `get_spe_irq_outlet`. | [OFW-4.93 lv2_kernel a:0x8000000000035770-0x800000000003579c] |
| On the console, the type 1 call got the ids in its row of `GAME_OS_SPE_CALLS`. | `LOGICAL_SPE_OBJECT_CAPTURE` |
| On the console, each type 0 call got four ids in a row: the SPE's and its three outlets'. | `LOGICAL_SPE_TYPE_0_CAPTURE` |
