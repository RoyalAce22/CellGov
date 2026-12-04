#!/bin/bash
# Build the ppu_addc_xer probe: addc with XER[CA] or XER[SO] set
# on entry. ppu/cases.h is rendered from cases.tsv by the
# cellgov_ppu test console_cases and committed.
NAME=ppu_addc_xer
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
