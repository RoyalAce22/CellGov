#!/bin/bash
# Build the ppu_vec_int_edge_cross_2 probe: the VMX integer arithmetic
# instructions: vaddcuw, vsubsbs, vsubshs, vsubsws, vsububm, vsubuhm,
# vsubuwm, vsububs and vsubuhs.
# ppu/cases.h is rendered from cases.tsv by the cellgov_ppu test
# console_cases and committed.
NAME=ppu_vec_int_edge_cross_2
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
