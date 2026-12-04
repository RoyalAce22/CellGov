#!/bin/bash
# Build the spu_raw_lifecycle probe: Raw SPU create and destroy, its
# interrupt, configuration and recovery calls, and one run through the
# problem-state window and the PU interrupt mailbox.
NAME=spu_raw_lifecycle
# The PPU stores the program into the Raw SPU's local store through
# the window itself, so it carries the program's words in a header.
SPU=asm
SPU_EMBED=words
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
