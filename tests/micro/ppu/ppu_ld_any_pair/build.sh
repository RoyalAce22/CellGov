#!/bin/bash
# Build the ppu_ld_any_pair probe: the 64-bit registers two adjacent
# ld loads leave when they are not one base at d and d+8.
NAME=ppu_ld_any_pair
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
