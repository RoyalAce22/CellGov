#!/bin/bash
# Build the ppu_or_rlwinm_pair probe: what an adjacent or (or mr) and
# rlwinm leave, for each rlwinm form, recording or not, a rotate into the
# or's target, a rotate of another register, and a branch into the
# rotate.
NAME=ppu_or_rlwinm_pair
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
