#!/bin/bash
# Build the ppu_code_store_text probe: a store into the process's own text segment.
NAME=ppu_code_store_text
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
