#!/bin/bash
# Build the ppu_exception_seen_lswi_ra_null probe: an invalid lswi r28,r30,16 with r30 = 0 in a child thread.
NAME=ppu_exception_seen_lswi_ra_null
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
