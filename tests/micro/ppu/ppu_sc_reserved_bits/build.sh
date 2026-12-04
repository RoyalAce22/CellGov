#!/bin/bash
# Build the ppu_sc_reserved_bits probe: getpid and getppid through a plain sc and through four sc words with reserved bits set, every one with bit 26 clear.
NAME=ppu_sc_reserved_bits
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
