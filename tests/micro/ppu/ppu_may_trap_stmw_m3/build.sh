#!/bin/bash
# Build the ppu_may_trap_stmw_m3 probe: stmw r28 to an address three bytes past a word boundary.
NAME=ppu_may_trap_stmw_m3
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
