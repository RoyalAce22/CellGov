#!/bin/bash
# Build the rsx_unnamed_methods probe: whether the 3D methods with no public
# name change memory that a program can read.
NAME=rsx_unnamed_methods
PPU_LIBS="-lrsx -lgcm_sys"
PRX_STUBS=1
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
