#!/bin/bash
# Build the lv2_rsx_answers probe: what the RSX context calls hand a game
# through libgcm, and what the raw RSX calls answer off its paths.
NAME=lv2_rsx_answers
PPU_LIBS="-lrsx -lgcm_sys"
PRX_STUBS=1
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
