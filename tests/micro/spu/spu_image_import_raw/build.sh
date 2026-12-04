#!/bin/bash
# Build the spu_image_import_raw probe: the raw SPU image import and
# close syscalls, with the SPU program carried as an ELF and flattened.
NAME=spu_image_import_raw
SPU=c
SPU_EMBED=blob
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
