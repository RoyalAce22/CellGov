#!/bin/bash
# Build the ppu_may_trap_lmw_m1 probe: lmw r28 from an address one byte past a word boundary.
NAME=ppu_may_trap_lmw_m1
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
