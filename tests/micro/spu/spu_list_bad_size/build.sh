#!/bin/bash
# Build the spu_list_bad_size microtest: a hardware probe of an MFC list
# put whose second element is above 16 KB, on an SPU thread group with
# an exception event.
NAME=spu_list_bad_size
SPU=c
SPU_CFLAGS="-DBAD_SIZE=0x4010u -DBAD_OFFSET=0x180u"
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
