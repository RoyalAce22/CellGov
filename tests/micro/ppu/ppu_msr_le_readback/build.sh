#!/bin/bash
# Build the ppu_msr_le_readback probe: whether the PPE keeps an MSR[LE]
# that rfid restores, read from the kernel-saved SRR1 of its own sc.
NAME=ppu_msr_le_readback
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
