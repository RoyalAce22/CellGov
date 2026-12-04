#!/bin/bash
# Build the ppu_exception_seen_tw probe: tw 31, r0, r0 (always traps) in a child thread.
NAME=ppu_exception_seen_tw
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
