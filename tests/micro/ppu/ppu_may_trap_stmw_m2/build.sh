#!/bin/bash
# Build the ppu_may_trap_stmw_m2 probe: stmw r28 to an address two bytes past a word boundary.
NAME=ppu_may_trap_stmw_m2
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
