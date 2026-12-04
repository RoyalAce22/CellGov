#!/bin/bash
# Build the spu_own_put_reservation microtest: a hardware probe that
# reserves a line on a raw SPU, issues one MFC command of its own over it,
# and reads back whether the conditional store still succeeds.
NAME=spu_own_put_reservation
SPU=asm
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
