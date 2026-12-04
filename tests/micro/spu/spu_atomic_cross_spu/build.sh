#!/bin/bash
# Build the spu_atomic_cross_spu microtest (two SPUs contending on
# a shared atomic line, driven by a PPU thread-group launcher).
NAME=spu_atomic_cross_spu
SPU=c
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
