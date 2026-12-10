#!/bin/bash
# Build the ppu_vec_int_edge_cross_4 probe: the VMX integer arithmetic
# instructions: vmulesh, vsumsws, vsum2sws, vsum4ubs, vsum4sbs,
# vsum4shs, vavgub, vavguh and vavguw.
# ppu/cases.h is rendered from cases.tsv by the cellgov_ppu test
# console_cases and committed.
NAME=ppu_vec_int_edge_cross_4
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
