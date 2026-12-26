#!/bin/bash
# Build the lv2_rsx_context_iomap hardware probe: which mappings
# sys_rsx_context_iomap (672) makes in a game's own RSX context.
NAME=lv2_rsx_context_iomap
PPU_LIBS="-lrsx -lgcm_sys"
PRX_STUBS=1
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
