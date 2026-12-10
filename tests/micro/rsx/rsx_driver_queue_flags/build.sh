#!/bin/bash
# Build the rsx_driver_queue_flags probe: what each RSX driver-queue
# method does to its head's flag word in the driver-info block.
NAME=rsx_driver_queue_flags
PPU_LIBS="-lrsx -lgcm_sys"
PRX_STUBS=1
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
