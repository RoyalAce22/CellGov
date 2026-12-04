#!/bin/bash
# Build the spu_float_edges microtest.
#
# spu/cases.S and cases.h are generated from cases.tsv: after editing it, run
# `CELLGOV_REGENERATE=1 cargo test -p cellgov_spu --test it
# the_generated_program_matches_cases_tsv`, then build.
NAME=spu_float_edges
SPU=c
SPU_SOURCES=/src/spu/cases.S
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
