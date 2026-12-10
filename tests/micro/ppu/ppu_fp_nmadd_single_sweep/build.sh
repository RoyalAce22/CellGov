#!/bin/bash
# Build the ppu_fp_nmadd_single_sweep probe: fnmadds and fnmsubs over
# every ordered triple of the single triple set.
# ppu/cases.h is rendered from cases.tsv by the cellgov_ppu test
# console_cases and committed.
NAME=ppu_fp_nmadd_single_sweep
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
