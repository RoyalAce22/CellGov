#!/bin/bash
# Build the spu_list_bad_ea microtest: a hardware probe of an MFC list
# put whose second element's effective address is 4 bytes past a 16-byte
# boundary, on an SPU thread group with an exception event.
NAME=spu_list_bad_ea
SPU=c
SPU_CFLAGS="-DBAD_SIZE=16u -DBAD_OFFSET=0x184u"
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
