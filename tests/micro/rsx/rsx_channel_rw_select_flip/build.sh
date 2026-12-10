#!/bin/bash
# Build the rsx_channel_rw_select_flip probe: whether the RSX channel
# that a read-write semaphore DMA select stopped still runs this later work.
NAME=rsx_channel_rw_select_flip
PPU_LIBS="-lrsx -lgcm_sys"
PRX_STUBS=1
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
