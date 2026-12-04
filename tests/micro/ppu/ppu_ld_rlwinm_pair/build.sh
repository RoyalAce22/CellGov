#!/bin/bash
# Build the ppu_ld_rlwinm_pair probe: what an adjacent ld from r1 and
# rlwinm leave, for each rlwinm form, recording or not, a rotate into the
# load's target, a rotate of another register, and a branch into the
# rotate.
NAME=ppu_ld_rlwinm_pair
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
