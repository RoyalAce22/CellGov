#!/bin/bash
# Build the ppu_issue_store_class_race probe: why a class pair of store
# misses right after its flush's sync runs faster than any variant of it.
NAME=ppu_issue_store_class_race
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
