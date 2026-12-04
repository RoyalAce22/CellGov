#!/bin/bash
# Build the ppu_or_add_pair probe: the 64-bit registers or then add
# leave, and a branch over the or into the add.
NAME=ppu_or_add_pair
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
