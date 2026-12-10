#!/bin/bash
# Build the rsx_semaphore_offset_classes probe: whether the RSX channel
# class and the 3D class keep separate semaphore offset registers.
NAME=rsx_semaphore_offset_classes
PPU_LIBS="-lrsx -lgcm_sys"
PRX_STUBS=1
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
