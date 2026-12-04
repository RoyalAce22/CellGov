#!/bin/bash
# Build the spu_convert_scales microtest: a hardware probe of the four
# float/integer conversions at every I8 value.
#
# gen_convert.py writes the conversions as SPU assembly into build/,
# and the driver links them into the SPU program.
mkdir -p /src/build
echo "=== Generating the conversions ==="
python3 /src/gen_convert.py /src/build/convert.S

NAME=spu_convert_scales
SPU=c
SPU_SOURCES=/src/build/convert.S
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
