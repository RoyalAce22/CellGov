#!/bin/bash
# Build the ppu_multi_form_load_pairs probe: the registers and CR0 an or
# then lwz, an ld from r1 then addi, and an lwz then or leave.
NAME=ppu_multi_form_load_pairs
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
