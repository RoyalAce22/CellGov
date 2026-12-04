/* PPU probe: one instruction that may end the process, run alone.
 *
 * Each row of cases.tsv is one case with its own ELF: the build defines
 * CGOV_ROW_<row ID>, and cases.h then gives the ELF that one case.
 * tests/micro/support/common/cgov_cases.h writes a progress record naming it
 * before it runs, so a run that ends inside the case still leaves a
 * frame; the final frame says it ran and holds what it recorded.
 */

#include <sys/process.h>

#include "cases.h"
#include "cgov_cases.h"

SYS_PROCESS_PARAM(1001, 0x10000)

int main(void)
{
    return cgov_cases_main();
}
