#!/bin/bash
# Build the ppu_vec_int_multiply_add_sweep probe: the VMX integer multiply-add and multiply-sum instructions.
# ppu/cases.h is rendered from cases.tsv by the cellgov_ppu test
# console_cases and committed.
NAME=ppu_vec_int_multiply_add_sweep
PPU_CFLAGS="-mcpu=cell -maltivec"
export CGOV_PS3_CFLAGS="-mcpu=cell -maltivec"
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
