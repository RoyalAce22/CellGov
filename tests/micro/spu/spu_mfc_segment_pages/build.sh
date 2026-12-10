#!/bin/bash
# Build the spu_mfc_segment_pages microtest: a hardware probe of SPU
# puts and gets to lines of the text and the PPU data segments' pages,
# past each segment's end.
NAME=spu_mfc_segment_pages
SPU=c
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
