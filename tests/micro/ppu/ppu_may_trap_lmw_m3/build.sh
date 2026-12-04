#!/bin/bash
# Build the ppu_may_trap_lmw_m3 probe: lmw r28 from an address three bytes past a word boundary.
NAME=ppu_may_trap_lmw_m3
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
