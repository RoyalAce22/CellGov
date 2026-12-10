#!/bin/bash
# Build the spu_rsx_label_putqlluc microtest: a hardware probe of an SPU
# putqlluc on a line of the RSX label block, storage the console maps
# caching-inhibited.
NAME=spu_rsx_label_putqlluc
SPU=c
PPU_LIBS="-lrsx -lgcm_sys"
PRX_STUBS=1
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
