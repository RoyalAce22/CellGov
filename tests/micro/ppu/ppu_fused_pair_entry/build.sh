#!/bin/bash
# Build the ppu_fused_pair_entry probe: a branch to the second of two
# adjacent instructions runs the instruction at the target.
NAME=ppu_fused_pair_entry
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
