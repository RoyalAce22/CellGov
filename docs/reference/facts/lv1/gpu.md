# The GPU hypercalls

The facts of the GPU hypercall `gpu_open` and of lv1's settings table,
the named values that lv1 reads before it opens the GPU. The facts come
from the 4.93 `lv1.self` and the 4.93 LV2 kernel, decrypted offline and
read with `cellgov dev disasm`. The repository holds no byte of either
image. The ABI facts are in `cellgov_ps3_abi::lv1::gpu`, and the
handler is in the GPU group of `cellgov_lv1`.
[../README.md](../README.md) gives the form of a page.

## `gpu_open`

| Fact | Citation |
| --- | --- |
| The 4.93 row of `GPU_OPEN_HANDLERS` holds the handler's address. | [OFW-4.93 lv1 a:0x20E908] |
| The handler keeps r3. | [OFW-4.93 lv1 a:0x20E92C] |
| The handler reads lv1's GPU state word from this TOC slot. | [OFW-4.93 lv1 a:0x352308] |
| For a state word above 1, the handler returns 0 and does nothing else. | [OFW-4.93 lv1 a:0x20E914-0x20E944] [OFW-4.93 lv1 a:0x20EBF4-0x20EC20] |
| The handler looks up `sys.boot.gos` in the settings table, with `DEFAULT_BOOT_MODE` as the default. | [OFW-4.93 lv1 a:0x20E948-0x20E960] |
| A value above `GPU_OPEN_BOOT_MODE_MAX` gets `GPU_OPEN_BOOT_MODE_R3`. | [OFW-4.93 lv1 a:0x20E964-0x20E968] [OFW-4.93 lv1 a:0x20EC24-0x20EC58] |
| The value 3 sets the state word to 1. | [OFW-4.93 lv1 a:0x20E96C-0x20E970] [OFW-4.93 lv1 a:0x20EC90-0x20EC98] |
| The handler takes a lock. | [OFW-4.93 lv1 a:0x20E974-0x20EAD0] |
| The handler calls the open function with r3 and a word of the calling partition. | [OFW-4.93 lv1 a:0x20C548] [OFW-4.93 lv1 a:0x20EAD4-0x20EAE8] |
| When the first-open byte is set, the handler clears it and calls the GPU start function with the object of the owner's slot. | [OFW-4.93 lv1 a:0x35B688] [OFW-4.93 lv1 a:0x20DF5C] [OFW-4.93 lv1 a:0x20EB58-0x20EB94] |
| The image sets the first-open byte. | [OFW-4.93 lv1 a:0x35B688] |
| An owner above 15 or an empty slot goes to a print path. | [OFW-4.93 lv1 a:0x20EC5C-0x20EC8C] |
| The print path calls the function at 0x2BA790. | [OFW-4.93 lv1 a:0x2BA790] [OFW-4.93 lv1 a:0x20EC8C] |
| The function at 0x2BA790 calls the function at 0x2B9618. | [OFW-4.93 lv1 a:0x2B9618] [OFW-4.93 lv1 a:0x2BA7BC] |
| The function at 0x2B9618 ends in a branch to itself. | [OFW-4.93 lv1 a:0x2B964C] |
| The `sys.lv1.rsxenable` check of the open function comes before its store of the owner word. | [OFW-4.93 lv1 a:0x20C594] [OFW-4.93 lv1 a:0x20C5C4] |
| The handler releases the lock and returns the open function's r3. | [OFW-4.93 lv1 a:0x20EAEC-0x20EB54] [OFW-4.93 lv1 a:0x20EBF4-0x20EC20] |
| The vector's entry zeroes the return slots. | [OFW-4.93 lv1 a:0x0C08] |

## The open function

| Fact | Citation |
| --- | --- |
| The open function looks up `sys.lv1.rsxenable` with no default. | [OFW-4.93 lv1 a:0x20C578-0x20C58C] |
| A value below `GPU_OPEN_RSX_ENABLE_MIN` gets `GPU_OPEN_DISABLED_R3`. | [OFW-4.93 lv1 a:0x20C590-0x20C594] [OFW-4.93 lv1 a:0x20C69C-0x20C6A8] |
| The handler returns `GPU_OPEN_DISABLED_R3` only when the first-open byte is clear. | [OFW-4.93 lv1 a:0x20EB58-0x20EB64] |
| The open function looks up `sys.lv1.rsxdebug`, with 0 as the default. | [OFW-4.93 lv1 a:0x20C598-0x20C5AC] |
| The open function reads the GPU owner word at 0x35B4C4, from this TOC slot. | [OFW-4.93 lv1 a:0x35B4C4] [OFW-4.93 lv1 a:0x352230] |
| The image holds `GPU_NO_OWNER` in the owner word. | [OFW-4.93 lv1 a:0x35B4C4] |
| An owner word other than `GPU_NO_OWNER` gets `GPU_OPEN_BUSY_R3`. | [OFW-4.93 lv1 a:0x20C5B0-0x20C5BC] [OFW-4.93 lv1 a:0x20C68C-0x20C698] |
| The open function stores the partition's word in the owner word. | [OFW-4.93 lv1 a:0x20C5C4] |
| A word not below `GPU_SLOTS`, or a slot of the GPU object table that holds an object, gets `GPU_OPEN_SLOT_R3`. | [OFW-4.93 lv1 a:0x20C5C0-0x20C5E8] |
| The open function allocates a GPU object of 456 bytes. | [OFW-4.93 lv1 a:0x20C60C-0x20C61C] |
| When the allocation gives an object, the open function calls the constructor with the object, r3 and the partition's word. | [OFW-4.93 lv1 a:0x20BE10] [OFW-4.93 lv1 a:0x20C620-0x20C628] |
| The constructor keeps r3 at +8 and the word at +24, and puts the object in the word's slot. | [OFW-4.93 lv1 a:0x20BE10-0x20BE38] |
| For a `sys.lv1.rsxdebug` of 3, the open function prints the time of the open. | [OFW-4.93 lv1 a:0x20C638-0x20C680] |
| The open function then returns 0. | [OFW-4.93 lv1 a:0x20C648] [OFW-4.93 lv1 a:0x20C684-0x20C688] |

## The GPU object table

| Fact | Citation |
| --- | --- |
| This TOC slot gives the table's address. | [OFW-4.93 lv1 a:0x352208] |
| The table is at 0x363E68. | [OFW-4.93 lv1 a:0x363E68] |
| The image holds 0 in each slot of the table. | [OFW-4.93 lv1 a:0x363E68-0x363EE7] |
| The open function takes a partition word of 15 or less. | [OFW-4.93 lv1 a:0x20C5C0-0x20C5C8] |
| The function at 0x20C6AC clears 128 bytes of the table. | [OFW-4.93 lv1 a:0x20C6AC-0x20C6C8] |

## The GPU state word

| Fact | Citation |
| --- | --- |
| The function at 0x20C6AC stores 0 in the state word on each of its returns. | [OFW-4.93 lv1 a:0x20C6AC] [OFW-4.93 lv1 a:0x20C7D0-0x20C7DC] [OFW-4.93 lv1 a:0x20C810-0x20C818] |
| The `gpu_open` handler stores 1 in the state word. | [OFW-4.93 lv1 a:0x20E96C-0x20E970] [OFW-4.93 lv1 a:0x20EC90-0x20EC98] |

## The 4.93 kernel's calls of `gpu_open`

| Fact | Citation |
| --- | --- |
| The kernel sends the call with r3 = 0. | [OFW-4.93 lv2_kernel a:0x80000000000E8F84-0x80000000000E8F8C] |
| For a nonzero r3, the kernel calls the function at 0x800000000004E928 with a string. | [OFW-4.93 lv2_kernel a:0x800000000004E928] [OFW-4.93 lv2_kernel a:0x80000000000E8F90-0x80000000000E8F9C] |
| The kernel's wrapper returns 0 for each r3. | [OFW-4.93 lv2_kernel a:0x80000000000E8F90-0x80000000000E8FB8] |
| A second wrapper sends the call with the r3 of its caller. | [OFW-4.93 lv2_kernel a:0x80000000000E9688-0x80000000000E9690] |

## The settings table

| Fact | Citation |
| --- | --- |
| This TOC slot holds the table's base. | [OFW-4.93 lv1 a:0x3573A0] |
| The function at 0x2BADBC loads the base. | [OFW-4.93 lv1 a:0x2BADBC] |

## The settings lookup

| Fact | Citation |
| --- | --- |
| The lookup function sums the bytes of the name, up to 32 bytes, and takes the low 7 bits of the sum as the first row. | [OFW-4.93 lv1 a:0x2BACB4] [OFW-4.93 lv1 a:0x2BACB4-0x2BACF8] |
| The lookup function compares the name with the name of the row. On a mismatch it goes to the next row, modulo 128, for at most 128 rows. | [OFW-4.93 lv1 a:0x2BAD04-0x2BAD88] |
| On a match, the lookup function stores the value of the row in the caller's word and returns 1. | [OFW-4.93 lv1 a:0x2BAD8C-0x2BADA0] |
| When no row matches, the lookup function returns 0, and the caller's word keeps the value that the caller put in it. | [OFW-4.93 lv1 a:0x2BADB4-0x2BADB8] |

## The settings insert

| Fact | Citation |
| --- | --- |
| The insert function puts a name and its value in the first empty row from the name's first row. It compares no name. | [OFW-4.93 lv1 a:0x2BADC4] [OFW-4.93 lv1 a:0x2BAE14-0x2BAE94] |

## The settings parse

| Fact | Citation |
| --- | --- |
| The parse function reads a text of at most 0x1000 bytes. | [OFW-4.93 lv1 a:0x2BAEF8] [OFW-4.93 lv1 a:0x2BAEF8-0x2BAF28] |
| The parse function drops spaces, tabs and carriage returns. | [OFW-4.93 lv1 a:0x2BAF88-0x2BAFA4] |
| The parse function reads a decimal value, or a hexadecimal value after `0x`. | [OFW-4.93 lv1 a:0x2BB0D0-0x2BB1C4] |
| The parse function inserts each pair. | [OFW-4.93 lv1 a:0x2BB144-0x2BB14C] |

## The settings load

| Fact | Citation |
| --- | --- |
| The load function fills the table from lv1's loader parameter block. | [OFW-4.93 lv1 a:0x2BB658] |
| The load function clears the table. | [OFW-4.93 lv1 a:0x2BB66C-0x2BB694] |
| With no block, or with a block whose first word is 9 or less, the load function returns with the table empty. | [OFW-4.93 lv1 a:0x2BB698-0x2BB6C8] |
| The load function parses the first text of the block, whose address and length are at +80 and +88. | [OFW-4.93 lv1 a:0x2BB6CC-0x2BB6D8] |
| The load function looks up `sys.ac.sd`. | [OFW-4.93 lv1 a:0x2BB6DC-0x2BB7B0] |
| For a nonzero `sys.ac.sd`, the load function parses the second text of the block, at +64 and +72, and returns. | [OFW-4.93 lv1 a:0x2BB868-0x2BB898] |
| When the second text's length is 0, the load function parses lv1's default text instead. | [OFW-4.93 lv1 a:0x2BB86C-0x2BB870] [OFW-4.93 lv1 a:0x2BB8B0-0x2BB8D8] |
| For a `sys.ac.sd` of 0, the load function sets the value of a `sys.cellos.flags` row to 0xFFFF. | [OFW-4.93 lv1 a:0x2BB7B4-0x2BB8AC] |
| The load function then parses lv1's default text. | [OFW-4.93 lv1 a:0x2BB8B0-0x2BB8D8] |

## The default text

| Fact | Citation |
| --- | --- |
| These TOC slots give the default text, 1632 bytes at 0x3B0D30. | [OFW-4.93 lv1 a:0x3573E0-0x3573EF] [OFW-4.93 lv1 a:0x3B0D30] |
| The text holds 60 lines. | [OFW-4.93 lv1 a:0x3B0D30-0x3B138F] |
| Line 12 gives `sys.lv1.rsxenable` the value `DEFAULT_RSX_ENABLE`, and line 13 gives `sys.lv1.rsxdebug` the value `DEFAULT_RSX_DEBUG`. | [OFW-4.93 lv1 a:0x3B0D30-0x3B138F] |
| No line names `sys.boot.gos`, `sys.ac.sd` or `sys.cellos.flags`. | [OFW-4.93 lv1 a:0x3B0D30-0x3B138F] |
