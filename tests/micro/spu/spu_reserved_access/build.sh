#!/bin/bash
# Build the spu_reserved_access microtest: a hardware probe of rdch and
# wrch on the reserved SPU channels and of the storage control MFC
# commands, on a raw SPU.
NAME=spu_reserved_access
SPU=asm
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
