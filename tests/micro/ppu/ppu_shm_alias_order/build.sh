#!/bin/bash
# Build the ppu_shm_alias_order probe: stores through two mappings of one
# shared-memory segment, and the word each mapping then reads.
NAME=ppu_shm_alias_order
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
