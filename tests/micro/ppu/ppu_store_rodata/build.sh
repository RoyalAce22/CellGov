#!/bin/bash
# Build the ppu_store_rodata probe: a store into the process's read-only data segment.
NAME=ppu_store_rodata
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
