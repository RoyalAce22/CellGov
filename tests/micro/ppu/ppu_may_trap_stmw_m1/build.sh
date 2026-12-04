#!/bin/bash
# Build the ppu_may_trap_stmw_m1 probe: stmw r28 to an address one byte past a word boundary.
NAME=ppu_may_trap_stmw_m1
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
