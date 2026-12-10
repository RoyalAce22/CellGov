#!/bin/bash
# Build the ppu_vec_int_edge_cross_6 probe: the VMX integer arithmetic
# instructions: vminub, vminuh, vminuw, vminsb, vminsh and vminsw.
# ppu/cases.h is rendered from cases.tsv by the cellgov_ppu test
# console_cases and committed.
NAME=ppu_vec_int_edge_cross_6
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
