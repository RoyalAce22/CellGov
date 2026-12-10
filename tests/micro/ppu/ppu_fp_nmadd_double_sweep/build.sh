#!/bin/bash
# Build the ppu_fp_nmadd_double_sweep probe: fnmadd and fnmsub over
# every ordered triple of the double triple set.
# ppu/cases.h is rendered from cases.tsv by the cellgov_ppu test
# console_cases and committed.
NAME=ppu_fp_nmadd_double_sweep
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
