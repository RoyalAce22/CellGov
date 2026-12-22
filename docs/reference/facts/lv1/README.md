# lv1 fact pages

The facts of the lv1 hypercalls, read from the decrypted `lv1.self` and
the LV2 kernel of each firmware with `cellgov dev disasm`, and from
captures of the reference console. The repository holds no byte of
either image, only these facts. One page covers one hypercall group of
`cellgov_lv1`, and the ABI facts in `cellgov_ps3_abi` of the same
hypercalls. [../README.md](../README.md) gives the form of a page.

| Page | Hypercall group |
| --- | --- |
| [network.md](network.md) | The network device: `net_set_interrupt_status_indicator`, `net_control`, `net_set_interrupt_mask`, and the interrupt event port calls. |
| [spe.md](spe.md) | The logical SPEs: `destruct_logical_spe`. |
