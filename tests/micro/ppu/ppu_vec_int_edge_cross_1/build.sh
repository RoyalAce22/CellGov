#!/bin/bash
# Build the ppu_vec_int_edge_cross_1 probe: the VMX integer arithmetic
# instructions: vaddsbs, vaddshs, vaddsws, vaddubm, vadduhm, vadduwm,
# vaddubs, vadduhs and vadduws.
# ppu/cases.h is rendered from cases.tsv by the cellgov_ppu test
# console_cases and committed.
NAME=ppu_vec_int_edge_cross_1
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
