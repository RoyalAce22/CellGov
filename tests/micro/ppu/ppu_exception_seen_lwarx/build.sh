#!/bin/bash
# Build the ppu_exception_seen_lwarx probe: lwarx from an address two bytes past a word boundary in a child thread.
NAME=ppu_exception_seen_lwarx
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
