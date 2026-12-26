# lv1_network_privilege

A read-only capture, in lv1 on the reference console at firmware 4.93,
of the values that `net_control` (hypercall 194) reads for its requests
2, 3 and 5 to 11 and for its codes with bit 0 set:

- the mask of the partitions that have the privilege, in the node
  `ios.net.eurus.lpar` of lpar 1's repository;
- the bytes at +24, +25 and +28 to +30 of the network device's global
  object, which tell the console's network hardware.

`cellgov_ps3_abi`'s `network_control_privilege_console_tests` holds
`NET_CONTROL_PRIVILEGE_MASK` and `CONSOLE_PORT_FLAGS` to this capture.

No probe runs, so this directory has no manifest and no runner frame.
The files under `peek/cech20-cex-493/` hold the words that the reads
returned.

## Method

- The console is the reference profile `cech20-cex-493`: a CECH-2001A on
  retail 4.93 with custom firmware (EvilNAT 4.93 PEX, Cobra 8.5) and
  webMAN MOD 1.47.48.
- On 2026-12-22, after the console had booted to the XMB,
  `cellgov ps3 peek --space lv1` read the words through webMAN's
  `peek.lv1` command:

  ```text
  cellgov ps3 peek --space lv1 --width 8 --address 0x3682B0,0x689550,0x689558,0x689560,0x689568
  cellgov ps3 peek --space lv1 --width 8 --address 0x689578,0x689580
  cellgov ps3 peek --space lv1 --width 1 --address 0x7C128,0x7C129,0x7C12C,0x7C12D,0x7C12E
  ```

- Every address comes from a capture that was committed before. The
  node is at 0x689510 in `list.tsv` of `lv1_repository_list`, and the
  global object is at 0x7C110 in `net_control.tsv` of
  `lv1_network_control`. The first command shows that both are still
  there: it reads the global object's address and the node's four key
  words.
- Each command read its page twice, and the two reads of each word
  agree. The runner wrote nothing to lv1 or lv2, used no poke, sent no
  hypercall and installed nothing on the console.
- No row of `tests/micro/console_crashes.tsv` covers these addresses.
  No address is MMIO.
- The page of lv1 heap that holds the global object also holds the
  console's MAC address. The runner writes only the words that a command
  names, so no console-identifying value is in this directory.

## Where lv1 reads the values

The shipped 4.93 `lv1.self`, decrypted offline and read with
`cellgov dev disasm`, gives the path.

- lv1 shifts the mask right by the caller's partition id and keeps the
  low bit [OFW-4.93 lv1 a:0x309830-0x309868]. It reads the mask from v1
  of the node at each check [OFW-4.93 lv1 a:0x309664-0x309728].
- A repository node holds its four key words at +64, v1 at +104 and v2
  at +112. The README of `lv1_repository_list` gives the layout.
- lv1's init sets the bytes at +24 to +30 from the boot parameter
  `sys.hw.config` [OFW-4.93 lv1 a:0x3AB4E4-0x3AB700].

## Files

| File | Rows | Holds |
|---|---|---|
| `flags.tsv` | 6 | for each word: its address, its field, its width in bytes, the number of reads, whether they agree, and its value |
| `node.tsv` | 1 | the node: the firmware, the key, the lv1 address of v1, the number of reads, whether they agree, and v1 and v2 |

The fields of `flags.tsv`:

- `global`: the doubleword at 0x3682B0, the address of the network
  device's global object.
- `wireless`: the byte at +24 of the global object.
- `port_switch`: the byte at +25 of the global object.
- `settable_0` to `settable_2`: the bytes at +28 to +30 of the global
  object, one for each port.

## The live values

- The mask is 4, so partition 2, the GameOS partition, has the
  privilege, and no other partition has it.
- `wireless` and `port_switch` are 0. Of the three ports, only port 2
  can take a negotiation mode.
- `settable_0` is 0, as `vlan_flag` of `lv1_network_vlan_fields` reads
  the same byte.

## What the capture does not settle

- It does not show what writes the node. The value is that of one
  console, which runs custom firmware.
- It does not read the wireless channel words, the word that names the
  Ethernet transceiver, or the console's link status. The first two lie
  behind pointers that no committed capture holds.
