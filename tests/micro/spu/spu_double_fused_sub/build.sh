#!/bin/bash
# Build the spu_double_fused_sub microtest: what the SPU computes for
# the double-precision fused forms dfms and dfnms, which take their
# addend from RT. spu/ops.S holds one kernel per form, plus the dfm
# whose rounded product the addend classes are built from, so the SPU
# program can read the instruction word that ran.
NAME=spu_double_fused_sub
SPU=c
SPU_SOURCES=/src/spu/ops.S
# The slot loop of a case has a trip count of four or two; unrolling it
# keeps the operand quadwords in registers instead of a local-store
# read-modify-write per word, which is most of the work in a case.
SPU_CFLAGS=-funroll-loops
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
