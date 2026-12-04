#!/bin/bash
# Build the spu_image_segments microtest (an SPU image built by hand,
# segment by segment, so the kernel's reading of each record field
# shows in the local store).
NAME=spu_image_segments
SPU=c
SPU_EMBED=blob
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
