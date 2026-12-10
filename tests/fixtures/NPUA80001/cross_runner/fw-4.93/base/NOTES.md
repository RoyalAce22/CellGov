---
content_id: NPUA80001
title: flOw
year: 2007
developer: thatgamecompany
engine: PhyreEngine
distribution: PSN HDD
checkpoint: ProcessExit
steps: 6578
convergence: No (outcome: ProcessExit vs Completed)
byte_parity: --
---

Does not converge with RPCS3 at the manifest's `process-exit`
checkpoint: outcomes are distinct.

CellGov reaches `process-exit` at step 6,578 (cumulative
1,683,968 instructions at the default budget of 256 per step).
The `_sys_process_get_paramsfo` record now carries the console's bytes
(the title id, no parental level), which moved this run from step 6,604
to step 6,578. The step numbers below that name the abort and the
pre-abort range were measured at step 6,604 and are not re-measured.
The boot trajectory is an EARLY ABORT: the title calls
`sys_process_exit(CELL_EABORT)` at step 5910, then runs its
atexit / cleanup sequence -- walking every registered module id
through the `_sys_prx_stop_module` / `_sys_prx_unload_module`
handshake -- then calls `sys_process_exit(1)` at the final step.
The runtime detects `NoRunnableUnit` and reports
`outcome=ProcessExit`. The cleanup generates 4 host-invariant
breaks: 1 SPU initialize, 1 PPU thread create with unmodeled
flag, 2 RSX `cellGcmResetFlipStatus`.

Why the abort: zero host-invariant breaks fire in `[0, 5910)`,
so the title's pre-abort fatal condition came back through a
normal syscall return (a wrong-value path) or a guest-side read
of zeroed engine state. Named candidates: the 528 silently-no-
op'd NV4097 methods in the bring-up FIFO; the absent SPURS SPU
thread spawn (BENCH_SPU_THREAD_INIT_WITNESS: count=0); the
unwired `sys_rsx_context_attribute(package_id=0x10A)` arm
returning CELL_EINVAL. Pinning the specific trigger is the
entry point for a future ISA-coverage / SPURS-bringup phase.

The 4 host-invariant breaks are all expected-benign: the SPU + PPU
init / thread warnings are pre-existing; the RSX attribute arm is an
honest not-implemented EINVAL return. The 39 `_sys_prx_stop_module`
breaks that previously dominated the count retired when the 482
stop handshake was modeled.

RPCS3 capture state (Stage E):
  outcome: Completed
  step: (not recorded in observation)
  checkpoint: ProcessExit (manifest)
  reached: yes -- RPCS3 boots flOw end-to-end through the
           gameplay loop and the operator-declared
           ProcessExit point.

The byte walk does not run; byte parity is undefined while
the outcomes differ.

## Next step

The next-phase entry point per the closed REF_ADDR finding is
the small load-bearing subset of NV4097 / SPURS / RSX-attribute
methods the pre-abort init path actually depends on -- not the
whole NV4097 table. Probe each pre-step-5910 title-side read
against the zero-state surface, identify the FIRST unexpected
value, trace backward to the producing method. Implement only
the methods the abort actually reads. After that load-bearing
subset lands, flOw's pre-abort init can proceed and the two
runners can converge at the manifest's ProcessExit checkpoint.
