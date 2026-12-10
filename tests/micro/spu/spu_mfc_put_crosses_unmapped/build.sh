#!/bin/bash
# Build the spu_mfc_put_crosses_unmapped microtest: a hardware probe of an
# SPU put that starts in the last line of the last page of the
# program's uninitialized data and runs into the next page, which the
# program does not map.
NAME=spu_mfc_put_crosses_unmapped
SPU=c
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
