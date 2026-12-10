#!/bin/bash
# Build the spu_mfc_storage_exception microtest: a hardware probe of an
# SPU put to a read-only page of the process and of a get through the
# SPU thread window at a slot that no thread holds.
NAME=spu_mfc_storage_exception
SPU=c
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
