#!/bin/bash
# Build the ppu_shm_alias probe: loads, stores and reservations through
# two mappings of one shared-memory segment.
NAME=ppu_shm_alias
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
