#!/bin/bash
# Build the spu_int_multiply_forms microtest: what the SPU computes for
# the 16-bit multiplies, including the accumulate and immediate forms.
#
# spu/record_check.c is a host run of the record packing in
# spu/record.h over the whole case table, against manifest.toml's result
# region size. It needs a host compiler, which the pinned ps3dev image
# does not carry, so the build runs it only where one exists.
NAME=spu_int_multiply_forms
SPU=c
SPU_SOURCES=/src/spu/runner.S
if command -v cc > /dev/null 2>&1; then
    echo "=== Checking the record packing on the host ==="
    cc -O2 -Wall -o "/tmp/record_check_$NAME" /src/spu/record_check.c
    "/tmp/record_check_$NAME" /src/manifest.toml
else
    echo "=== No host compiler: skipping spu/record_check.c ==="
fi
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
