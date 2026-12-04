#!/bin/bash
# Build the ppu_reference_vectors probe: the PPU results the documents
# leave undefined, with controls the documents fix. cases.tsv is written
# by the cellgov_fuzz test ppu_documented (CELLGOV_REGENERATE=1);
# ppu/cases.h is rendered from it by the cellgov_ppu test console_cases.
# Both are committed.
NAME=ppu_reference_vectors
PPU_CFLAGS=-maltivec
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
