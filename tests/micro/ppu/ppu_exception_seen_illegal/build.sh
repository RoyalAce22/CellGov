#!/bin/bash
# Build the ppu_exception_seen_illegal probe: a word with an unassigned primary opcode (0x04000000) in a child thread.
NAME=ppu_exception_seen_illegal
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
