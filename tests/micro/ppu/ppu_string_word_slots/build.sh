#!/bin/bash
# Build the ppu_string_word_slots probe: where lswi and stswi put the
# bytes of a doubleword in problem state.
NAME=ppu_string_word_slots
PPU_CFLAGS=-mcpu=cell
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
