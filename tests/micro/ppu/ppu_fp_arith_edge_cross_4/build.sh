#!/bin/bash
# Build the ppu_fp_arith_edge_cross_4 probe: the scalar floating-point
# arithmetic and multiply-add instructions: fdivs., fsqrt, fsqrt.,
# fsqrts, fsqrts., fres, fres., frsqrte, frsqrte., fsel, fsel., fmadd
# and fmadd.
# ppu/cases.h is rendered from cases.tsv by the cellgov_ppu test
# console_cases and committed.
NAME=ppu_fp_arith_edge_cross_4
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
