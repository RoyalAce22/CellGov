#!/bin/bash
# Build the ppu_touch_alias_line probe: which line a touch brings in
# when the line's real page is mapped at two effective addresses.
NAME=ppu_touch_alias_line
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
