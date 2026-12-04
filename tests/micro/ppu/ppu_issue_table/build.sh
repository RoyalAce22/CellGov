#!/bin/bash
# Build the ppu_issue_table probe: timed PPU loops, one per table latency
# of the PPU guest-time model, each timed with mftb.
NAME=ppu_issue_table
# -mcpu=cell enables the VMX instructions the vector loops time.
PPU_CFLAGS="-mcpu=cell -maltivec"
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
