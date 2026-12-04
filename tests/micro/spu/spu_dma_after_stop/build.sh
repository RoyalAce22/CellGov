#!/bin/bash
# Build the spu_dma_after_stop microtest: a hardware probe of whether
# the MFC finishes transfers its SPU queued before it stopped.
NAME=spu_dma_after_stop
SPU=asm
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
