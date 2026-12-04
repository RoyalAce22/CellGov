#!/bin/bash
# Build the ppu_issue_mffs_younger probe: when the vector-scalar
# instructions younger than an mffs run, timed with mftb.
NAME=ppu_issue_mffs_younger
PPU_CFLAGS=-mcpu=cell
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
