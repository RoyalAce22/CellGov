/* The kernels of spu_float_estimate_forms, one for each form under
 * test. frest and frsqest serve twice: as the form under test and as
 * the helper whose result a case of fi reads in RB.
 *
 * Kernel k is the two words at cgov_kernels + 8 * k: the instruction,
 * then bi $0. It reads RA in $3 and RB in $4 and leaves its result in
 * $3, the SPU ABI's first argument and return registers, so the C
 * program calls it through a function pointer and reads the instruction
 * word that ran out of the first of the two words.
 *
 * The order matches the kernel indices in spu/table.h.
 */

	.text
	.global	cgov_kernels
	.align	3
cgov_kernels:
	frest	$3,$3		/* K_FREST   */
	bi	$0
	frsqest	$3,$3		/* K_FRSQEST */
	bi	$0
	fi	$3,$3,$4	/* K_FI      */
	bi	$0
	fesd	$3,$3		/* K_FESD    */
	bi	$0
