# Hypervisor

lv1 is the PS3 hypervisor. A partition's kernel calls it with
hypercalls, and lv1's own processes serve some of the kernel's
requests. CellGov boots the real GameOS kernel (`lv2_kernel.self`) on
its PPU, and its hypervisor, `cellgov_lv1`, answers that kernel's
hypercalls in lv1's place. It does not run or emulate lv1, and the
repository holds no byte of lv1.

## Where to start reading

- `cellgov_lv1`: the hypervisor. The crate documentation gives the
  handler contract and the order of the answers.
- `cellgov_lv1::group`: one module for each hypercall family, with the
  registration of each number beside its handler, the family's state
  and the changes an answer makes to it.
- `cellgov_ps3_abi::lv1`: the facts that the answers come from, one
  module for each family. Each item's documentation keeps the firmware
  reading behind its value, with its citation.
- `docs/reference/lv1/`: the generated censuses of the hypercall numbers
  and of the repository nodes.

## The services it answers

The families follow `cellgov_lv1::group`:

- memory and the page table;
- interrupt delivery: interrupt state bitmaps, event ports, irq plugs
  and outlets, interrupt masks, event sends, pause and end of interrupt;
- the partition: the logical PPE, the repository, the logical console
  and time;
- the device bus, and the storage, GPU and network devices;
- the logical SPEs (`cellgov_ps3_abi::lv1::spe`);
- the virtual UART and the three lv1 services that answer the requests on
  its service ports, the AV manager (port 0), the system manager (port 2)
  and the dispatcher manager (port 10) (`cellgov_ps3_abi::lv1::uart`).

The hypervisor also adds to each answer the external interrupts that
the call causes, and tests a thread's take of a mediated external
interrupt as lv1's handler tests it. A number with no handler goes to
the null backend, and the hypervisor keeps a witness of it. `docs/reference/lv1/README.md` lists each number
and its state.

## Invariants

- **Effects only.** A handler is a pure function of the request, the
  firmware version, the group states and the caller's real address
  space. It writes no guest state. Its answer is r3, the output
  registers, memory writes, which can leave bytes with no known value,
  and page table loads, which the runtime applies as effects, and a list of state changes, which the
  hypervisor applies. A case that the hypervisor cannot answer is a
  typed refusal that stops the run, never a guessed value.
- **One answer order.** lv1's own `sc` vector answers first, then the
  handler, then the null backend.
- **Every value has a source.** Each value an answer gives is a fact in
  `cellgov_ps3_abi::lv1` with its source: a firmware tag
  whose window `cellgov dev disasm` reads,
  a console capture, or for a repository node a private backup of
  the console's system controller EEPROM. A value that lv1's own state decides, such as an
  object id that the partition's other objects decide, comes from a
  capture of the GameOS kernel's call, never from an image read. The
  values of the hardware that CellGov declares, such as its display, its
  Blu-ray drive and its disk, are CellGov's choice.
- **Keyed by firmware.** A fact holds for the firmware versions whose
  images show it. A lookup for a version with no reading gives `None`,
  and the handler refuses rather than reuse another version's value.
- **Return slots.** lv1's hypercall vector zeroes the return slots
  before a handler runs. So an output register that the handler does
  not write returns 0, and the answers keep that rule. After a call
  that lv1 sends to a service, some registers hold data with no source,
  and CellGov gives 0 in them.
- **lv1's processes are not modelled.** The peers of the service ports
  run in lv1's own processes. CellGov holds their replies to the
  partition's requests as facts, and models no event that a service
  raises on its own.

The firmware readings are of the 4.93 `lv1.self` and `lv2_kernel.self`,
decrypted offline.
