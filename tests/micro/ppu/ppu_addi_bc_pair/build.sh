#!/bin/bash
# Build the ppu_addi_bc_pair probe: what an adjacent addi and bc leave,
# for a counted loop, an li with r0 nonzero, a wrap before a beq that
# falls through, a bdnz to its own address, and a branch into the bdnz.
NAME=ppu_addi_bc_pair
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
