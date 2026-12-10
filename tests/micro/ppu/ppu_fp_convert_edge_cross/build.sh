#!/bin/bash
# Build the ppu_fp_convert_edge_cross probe: the scalar floating-point
# rounding and conversion instructions: frsp, frsp., fcfid, fcfid.,
# fctid, fctid., fctidz, fctidz., fctiw, fctiw., fctiwz and fctiwz.
# ppu/cases.h is rendered from cases.tsv by the cellgov_ppu test
# console_cases and committed.
NAME=ppu_fp_convert_edge_cross
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
