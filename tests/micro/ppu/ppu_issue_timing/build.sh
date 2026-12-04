#!/bin/bash
# Build the ppu_issue_timing probe: timed PPU loops, one per term of the
# PPU guest-time model, each timed with mftb.
NAME=ppu_issue_timing
# -mcpu=cell enables the VMX instruction the vaddfp loop times.
PPU_CFLAGS="-mcpu=cell -maltivec"
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
