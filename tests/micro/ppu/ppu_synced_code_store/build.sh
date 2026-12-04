#!/bin/bash
# Build the ppu_synced_code_store probe: a stored instruction run after
# dcbst, sync, icbi and isync.
NAME=ppu_synced_code_store
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
