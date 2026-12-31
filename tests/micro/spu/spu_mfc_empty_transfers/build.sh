#!/bin/bash
# Build the spu_mfc_empty_transfers microtest: a hardware probe of SPU
# transfers of size 0, and sdcrz commands of less than one block, whose
# effective address is on an unmapped page or past the effective-address
# limit.
NAME=spu_mfc_empty_transfers
SPU=c
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
