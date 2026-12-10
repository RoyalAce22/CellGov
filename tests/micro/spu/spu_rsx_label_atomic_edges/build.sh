#!/bin/bash
# Build the spu_rsx_label_atomic_edges microtest: a hardware probe of an
# SPU putlluc on a word of the RSX label block and of a getllar at an
# address inside a label line, both on storage the console maps
# caching-inhibited.
NAME=spu_rsx_label_atomic_edges
SPU=c
PPU_LIBS="-lrsx -lgcm_sys"
PRX_STUBS=1
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
