#!/bin/bash
# Build the spu_image_close_edges probe: two imports of one ELF, the
# close of one, and the close of a user image record.
NAME=spu_image_close_edges
SPU=c
SPU_EMBED=blob
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
