#!/bin/bash
# Build the rsx_flip_status_transition microtest.
NAME=rsx_flip_status_transition
PPU_LIBS="-lrsx -lgcm_sys"
PRX_STUBS=1
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
