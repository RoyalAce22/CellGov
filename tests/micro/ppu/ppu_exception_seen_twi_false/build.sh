#!/bin/bash
# Build the ppu_exception_seen_twi_false probe: twi 4, r3, 1 with r3 = 0 (does not trap) in a child thread.
NAME=ppu_exception_seen_twi_false
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
