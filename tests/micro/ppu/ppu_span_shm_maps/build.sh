#!/bin/bash
# Build the ppu_span_shm_maps probe: a doubleword ld and std across two 64 KiB segments mapped end to end.
NAME=ppu_span_shm_maps
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
