#!/bin/bash
# Build the ppu_vsub_carry probe: vaddcuw, vsububm, vsubuhm, vsubuwm
# and vsubcuw over operand classes. ppu/cases.h is rendered from
# cases.tsv by the cellgov_ppu test console_cases and committed.
NAME=ppu_vsub_carry
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
