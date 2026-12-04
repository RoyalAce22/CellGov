#!/bin/bash
# Build the ppu_exception_seen_lmw_ra probe: an invalid lmw r28,0(r30) over mapped words in a child thread.
NAME=ppu_exception_seen_lmw_ra
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
