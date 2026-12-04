#!/bin/bash
# Build the ppu_exception_seen_lwz probe: lwz from an address one byte past a word boundary in a child thread.
NAME=ppu_exception_seen_lwz
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
