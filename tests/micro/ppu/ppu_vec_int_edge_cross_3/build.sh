#!/bin/bash
# Build the ppu_vec_int_edge_cross_3 probe: the VMX integer arithmetic
# instructions: vsubuws, vsubcuw, vmuloub, vmulouh, vmulosb, vmulosh,
# vmuleub, vmuleuh and vmulesb.
# ppu/cases.h is rendered from cases.tsv by the cellgov_ppu test
# console_cases and committed.
NAME=ppu_vec_int_edge_cross_3
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
