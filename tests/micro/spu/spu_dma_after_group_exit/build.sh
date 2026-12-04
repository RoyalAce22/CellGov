#!/bin/bash
# Build the spu_dma_after_group_exit microtest: a hardware probe of whether
# the MFC finishes transfers an SPU thread queued before it exited its group.
NAME=spu_dma_after_group_exit
SPU=asm
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
