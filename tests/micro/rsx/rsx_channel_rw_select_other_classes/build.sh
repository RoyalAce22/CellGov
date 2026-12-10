#!/bin/bash
# Build the rsx_channel_rw_select_other_classes probe: whether methods of
# the 3D class and the driver-queue methods take effect after a read-write
# semaphore DMA select stops the RSX channel.
NAME=rsx_channel_rw_select_other_classes
PPU_LIBS="-lrsx -lgcm_sys"
PRX_STUBS=1
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
