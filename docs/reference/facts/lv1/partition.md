# The partition hypercalls

The facts of the partition hypercalls of `cellgov_lv1`: the repository,
the logical console, the DABR, the real-time clock, the partition
shutdown, and the logical PPE and partition ids. They come from the
decrypted 4.93 `lv1.self`, read with `cellgov dev disasm`, and from
captures of the reference console. One section covers one hypercall or
one handler path. [../README.md](../README.md) gives the form of a page.

## `get_logical_partition_id`

| Fact | Citation |
| --- | --- |
| The handler writes only the return slot of r4. | [OFW-4.93 lv1 a:0x2EBDA8-0x2EBDC4] |

## `comm_dev_logical_console_construct`

| Fact | Citation |
| --- | --- |
| With the console gate off, the handler of hypercall 105 puts 0 in r3 for any input and does nothing else. | [OFW-4.93 lv1 a:0x312800-0x312814] |

## `comm_dev_logical_console_send`

| Fact | Citation |
| --- | --- |
| With the console gate off, the handler of hypercall 107 puts 0 in r3 and the count from r4 in r4 for any count, and moves no byte. | [OFW-4.93 lv1 a:0x312FA8-0x312FB4] |

## `comm_dev_logical_console_flush`

| Fact | Citation |
| --- | --- |
| With the console gate off, the handler of hypercall 109 puts 0 in r3 for any console id and does nothing else. | [OFW-4.93 lv1 a:0x313314-0x313320] |

## `shutdown_logical_partition`

| Fact | Citation |
| --- | --- |
| The handler passes the command in r3 to the partition's state change. | [OFW-4.93 lv1 a:0x2EBF5C-0x2EC080] |
| For a running partition, state 0, the state change keeps the command and does not check it. | [OFW-4.93 lv1 a:0x2CBCBC-0x2CBF68] |
| For a partition in state 0, the state change moves the partition to an ending state. | [OFW-4.93 lv1 a:0x2CBCBC-0x2CBF68] |
| For a partition in state 0, the state change tells each listener of the partition. | [OFW-4.93 lv1 a:0x2CBCBC-0x2CBF68] |
| For a partition in state 0, the state change returns 0. | [OFW-4.93 lv1 a:0x2CBCBC-0x2CBF68] |
| The handler returns `LV1_SUCCESS` unless the state change returns 5. | [OFW-4.93 lv1 a:0x2EBF5C-0x2EC080] |
