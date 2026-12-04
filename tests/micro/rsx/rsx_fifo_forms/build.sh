#!/bin/bash
# Build the rsx_fifo_forms probe: what each RSX command header form does
# in libgcm's command buffer.
NAME=rsx_fifo_forms
PPU_LIBS="-lrsx -lgcm_sys"
PRX_STUBS=1
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
