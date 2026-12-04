#!/bin/bash
# Build the spu_raw_window_modes probe: a Raw SPU's signal-notification
# modes, its start address and its outbound interrupt mailbox, driven
# through the problem-state window.
NAME=spu_raw_window_modes
# The PPU stores the program into the Raw SPU's local store through
# the window itself, so it carries the program's words in a header.
SPU=asm
SPU_EMBED=words
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
