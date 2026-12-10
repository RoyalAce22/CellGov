#!/bin/bash
# Build the rsx_channel_semaphore_rw_select probe: whether the RSX
# channel executes methods again after a read-write semaphore DMA select.
NAME=rsx_channel_semaphore_rw_select
PPU_LIBS="-lrsx -lgcm_sys"
PRX_STUBS=1
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
