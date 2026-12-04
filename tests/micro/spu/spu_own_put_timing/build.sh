#!/bin/bash
# Build the spu_own_put_timing microtest: a hardware probe that
# reserves a line on a raw SPU, issues one MFC command of its own over it,
# and reads the lost event before and after the command completes.
NAME=spu_own_put_timing
SPU=asm
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
