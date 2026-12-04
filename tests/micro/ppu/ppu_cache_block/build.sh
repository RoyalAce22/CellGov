#!/bin/bash
# Build the ppu_cache_block probe: the cache-block instructions and the
# data-stream hints.
NAME=ppu_cache_block
PPU_CFLAGS=-maltivec
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
