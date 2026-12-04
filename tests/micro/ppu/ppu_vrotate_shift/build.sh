#!/bin/bash
# Build the ppu_vrotate_shift probe: the element rotates and the byte
# and half-word shifts over every count. ppu/cases.h is rendered from
# cases.tsv by the cellgov_ppu test console_cases and committed.
NAME=ppu_vrotate_shift
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
