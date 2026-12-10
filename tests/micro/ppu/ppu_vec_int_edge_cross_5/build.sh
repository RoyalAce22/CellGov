#!/bin/bash
# Build the ppu_vec_int_edge_cross_5 probe: the VMX integer arithmetic
# instructions: vavgsb, vavgsh, vavgsw, vmaxub, vmaxuh, vmaxuw, vmaxsb,
# vmaxsh and vmaxsw.
# ppu/cases.h is rendered from cases.tsv by the cellgov_ppu test
# console_cases and committed.
NAME=ppu_vec_int_edge_cross_5
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
