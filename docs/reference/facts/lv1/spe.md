# The logical SPE hypercalls

The facts of the logical SPE hypercalls of `cellgov_lv1` and of their
ABI facts in `cellgov_ps3_abi::lv1::spe`. They come from the decrypted
4.93 `lv1.self`, read with `cellgov dev disasm`, and from captures of
the reference console. One section covers one hypercall or one handler
path. [../README.md](../README.md) gives the form of a page.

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
