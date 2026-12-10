#!/bin/bash
# Build lv2_paramsfo_fields: what _sys_process_get_paramsfo (30) writes for a title whose PARAM.SFO sets PARENTAL_LEVEL, ATTRIBUTE, APP_VER and VERSION to values that are not zero.
# The shared packaging writes the PARAM.SFO of every microtest; this test
# then writes its own over it, so the console and CellGov both read the
# record in param_sfo.xml.
NAME=lv2_paramsfo_fields
. "${COMMON:-/src/../../support/common}/build_microtest.sh"

echo "=== Writing the PARAM.SFO of $NAME ==="
sfo --fromxml /src/param_sfo.xml "$OUT/ps3/PARAM.SFO" --title="CellGov $NAME"
