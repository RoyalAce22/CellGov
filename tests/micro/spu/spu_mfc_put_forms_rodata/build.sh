#!/bin/bash
# Build the spu_mfc_put_forms_rodata microtest: a hardware probe of each
# form of SPU put to a line of the program's read-only data.
NAME=spu_mfc_put_forms_rodata
SPU=c
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
