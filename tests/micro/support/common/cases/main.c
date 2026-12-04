/* PPU program of a table-driven probe that has no ppu/main.c of its own.
 *
 * The probe's cases.tsv lists its cases, and ppu/cases.h is that table
 * rendered. build_microtest.sh builds this file with the probe's ppu/
 * on the include path, so "cases.h" names the probe's table.
 * tests/micro/support/common/cgov_cases.h runs the cases and writes the frame.
 */

#include <sys/process.h>

#include "cases.h"
#include "cgov_cases.h"

SYS_PROCESS_PARAM(1001, 0x10000)

int main(void)
{
    return cgov_cases_main();
}
