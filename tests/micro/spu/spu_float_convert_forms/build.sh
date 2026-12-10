#!/bin/bash
# Build the spu_float_convert_forms microtest: what the SPU computes for
# the conversions between integers and single precision, csflt, cuflt,
# cflts and cfltu, at every scale their immediate field encodes.
# spu/ops.S holds a kernel for each scale of each form, so the SPU
# program can read the instruction word that ran.
NAME=spu_float_convert_forms
SPU=c
SPU_SOURCES=/src/spu/ops.S
# The slot loop of a case has a trip count of four or two; unrolling it
# keeps the operand quadwords in registers instead of a local-store
# read-modify-write per word, which is most of the work in a case.
SPU_CFLAGS=-funroll-loops
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
