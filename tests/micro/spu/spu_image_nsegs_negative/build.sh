#!/bin/bash
# Build the spu_image_nsegs_negative probe: a user image whose segment
# count is -1, built by hand from a flattened blob.
NAME=spu_image_nsegs_negative
SPU=c
SPU_EMBED=blob
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
