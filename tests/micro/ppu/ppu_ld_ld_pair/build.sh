#!/bin/bash
# Build the ppu_ld_ld_pair probe: the 64-bit registers two adjacent ld
# loads from one base at d and d+8 leave.
NAME=ppu_ld_ld_pair
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
