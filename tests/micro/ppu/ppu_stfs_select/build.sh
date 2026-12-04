#!/bin/bash
# Build the ppu_stfs_select probe: the word stfs writes for doubles a
# single cannot hold.
NAME=ppu_stfs_select
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
