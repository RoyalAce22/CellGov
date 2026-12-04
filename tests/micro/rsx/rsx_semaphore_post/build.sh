#!/bin/bash
# Build the rsx_semaphore_post microtest.
NAME=rsx_semaphore_post
PPU_LIBS="-lrsx -lgcm_sys"
PRX_STUBS=1
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
