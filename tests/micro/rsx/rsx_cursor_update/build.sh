#!/bin/bash
# Build the rsx_cursor_update hardware probe.
NAME=rsx_cursor_update
PPU_LIBS="-lrsx -lgcm_sys"
PRX_STUBS=1
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
