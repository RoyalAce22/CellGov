#!/bin/bash
# Build the ppu_mtlr_addi_pair probe: the LR and register an mtlr
# followed by an addi leave.
NAME=ppu_mtlr_addi_pair
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
