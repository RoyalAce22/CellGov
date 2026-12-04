#!/bin/bash
# Build the rsx_flip_status_set hardware probe.
NAME=rsx_flip_status_set
PPU_LIBS="-lrsx -lgcm_sys"
PRX_STUBS=1
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
