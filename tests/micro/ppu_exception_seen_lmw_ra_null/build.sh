#!/bin/bash
# Build the ppu_exception_seen_lmw_ra_null probe: an invalid lmw r28,0(r30) with r30 = 0 in a child thread.
NAME=ppu_exception_seen_lmw_ra_null
. "${COMMON:-/src/../common}/build_microtest.sh"
