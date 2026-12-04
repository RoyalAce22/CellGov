#!/bin/bash
# Build the ppu_code_call_data probe: a call into a buffer in the title's data segment that holds li r3,1; blr.
NAME=ppu_code_call_data
. "${COMMON:-/src/../../support/common}/build_microtest.sh"

# Show the segments and the address of the code buffer; the build fails
# when the ELF has no symbol named code.
${PPU_PREFIX}-readelf -lW "$OUT/$NAME.elf"
${PPU_PREFIX}-nm "$OUT/$NAME.elf" | grep -w code
