#!/bin/bash
# Build the spu_dma_after_exit microtest: a hardware probe of whether
# the MFC finishes transfers an SPU thread queued before it exited.
NAME=spu_dma_after_exit
SPU=asm
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
