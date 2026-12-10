#!/bin/bash
# Build the spu_rsx_control_block_getllar microtest: a hardware probe of an
# SPU getllar on lines across the RSX context's control block.
NAME=spu_rsx_control_block_getllar
SPU=c
PPU_LIBS="-lrsx -lgcm_sys"
PRX_STUBS=1
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
