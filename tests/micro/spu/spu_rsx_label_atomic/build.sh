#!/bin/bash
# Build the spu_rsx_label_atomic microtest: a hardware probe of an SPU
# getllar and putllc on a word of the RSX label block, which the console
# maps caching-inhibited.
NAME=spu_rsx_label_atomic
SPU=c
PPU_LIBS="-lrsx -lgcm_sys"
PRX_STUBS=1
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
