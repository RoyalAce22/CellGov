#!/bin/bash
# Build the spu_dma_contention microtest: SPU DMA queueing, lists,
# local-store arbitration and EIB contention read from the decrementer.
NAME=spu_dma_contention
SPU=c
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
