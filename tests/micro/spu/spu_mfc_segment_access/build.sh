#!/bin/bash
# Build the spu_mfc_segment_access microtest: a hardware probe of SPU
# puts and gets to lines of each kind of program segment, and to the
# read-only data page past the segment's end.
NAME=spu_mfc_segment_access
SPU=c
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
