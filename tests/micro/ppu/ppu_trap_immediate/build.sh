#!/bin/bash
# Build the ppu_trap_immediate probe: twi and tdi whose TO-selected
# conditions do not hold, so neither traps. ppu/cases.h is rendered from cases.tsv by the
# cellgov_ppu test console_cases and committed.
NAME=ppu_trap_immediate
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
