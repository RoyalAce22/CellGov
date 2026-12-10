#!/bin/bash
# Build the spu_mfc_segment_edges microtest: a hardware probe of SPU
# commands on addresses in and beyond the program's segments, of
# lock-line commands on the PPU data, and of the PPU stack and allocated
# memory.
NAME=spu_mfc_segment_edges
SPU=c
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
