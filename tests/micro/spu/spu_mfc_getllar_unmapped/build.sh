#!/bin/bash
# Build the spu_mfc_getllar_unmapped microtest: a hardware probe of
# getllar commands on pages that the program does not map, in the
# effective segment of its SPU segments, beside gets on the same page.
NAME=spu_mfc_getllar_unmapped
SPU=c
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
