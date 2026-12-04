#!/bin/bash
# Build the spu_dma_timing microtest: SPU DMA timing read from the
# decrementer.
NAME=spu_dma_timing
SPU=c
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
