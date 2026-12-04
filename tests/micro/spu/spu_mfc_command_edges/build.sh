#!/bin/bash
# Build the spu_mfc_command_edges microtest: a hardware probe of MFC
# command edges on a raw SPU: the parameter channels after a command, a
# stall ack on an idle tag group, and a reserved tag-update value.
NAME=spu_mfc_command_edges
SPU=asm
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
