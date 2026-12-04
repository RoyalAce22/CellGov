#!/bin/bash
# Build the ppu_lv2_call_heavy probe: the PRX module, thread and memory
# calls on their success path, each call timed alone with mftb.
NAME=ppu_lv2_call_heavy
PPU_CFLAGS=-mcpu=cell
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
