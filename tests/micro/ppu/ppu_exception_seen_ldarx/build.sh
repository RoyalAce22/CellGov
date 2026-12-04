#!/bin/bash
# Build the ppu_exception_seen_ldarx probe: ldarx from an address four bytes past a doubleword boundary in a child thread.
NAME=ppu_exception_seen_ldarx
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
