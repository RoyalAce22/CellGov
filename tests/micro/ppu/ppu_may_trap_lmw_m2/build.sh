#!/bin/bash
# Build the ppu_may_trap_lmw_m2 probe: lmw r28 from an address two bytes past a word boundary.
NAME=ppu_may_trap_lmw_m2
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
