#!/bin/bash
# Build the ppu_vec_int_arith_sweep probe: the VMX integer arithmetic instructions.
# ppu/cases.h is rendered from cases.tsv by the cellgov_ppu test
# console_cases and committed.
NAME=ppu_vec_int_arith_sweep
PPU_CFLAGS="-mcpu=cell -maltivec"
export CGOV_PS3_CFLAGS="-mcpu=cell -maltivec"
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
