#!/bin/bash
# Build the ppu_user_msr probe: what the MSR a PS3 user thread runs
# under shows to the main thread and to one created thread.
NAME=ppu_user_msr
# -mcpu=cell enables the VMX instruction the first-vector case runs.
PPU_CFLAGS="-mcpu=cell -maltivec"
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
