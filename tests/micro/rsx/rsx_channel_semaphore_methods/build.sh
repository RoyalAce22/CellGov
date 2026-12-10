#!/bin/bash
# Build the rsx_channel_semaphore_methods probe: what the RSX channel's
# reference and semaphore methods do to memory the PPU can read.
NAME=rsx_channel_semaphore_methods
PPU_LIBS="-lrsx -lgcm_sys"
PRX_STUBS=1
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
