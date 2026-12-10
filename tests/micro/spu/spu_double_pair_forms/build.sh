#!/bin/bash
# Build the spu_double_pair_forms microtest: what the SPU computes for
# the double-precision pair forms dfa, dfs and dfm and for frds, the
# rounding of a double to a single. spu/ops.S holds one kernel per
# form, so the SPU program can read the instruction word that ran.
NAME=spu_double_pair_forms
SPU=c
SPU_SOURCES=/src/spu/ops.S
# The slot loop of a case has a trip count of four or two; unrolling it
# keeps the operand quadwords in registers instead of a local-store
# read-modify-write per word, which is most of the work in a case.
SPU_CFLAGS=-funroll-loops
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
