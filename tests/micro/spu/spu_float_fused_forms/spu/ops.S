/* The kernels of spu_float_fused_forms, one for each form under test
 * and one for the fm that gives the rounded product the addend classes
 * are built from.
 *
 * Kernel k is the two words at cgov_kernels + 8 * k: the instruction,
 * then bi $0. It reads RA in $3, RB in $4 and RC in $5 and leaves its
 * result in $3, the SPU ABI's first argument and return registers, so
 * the C program calls it through a function pointer and reads the
 * instruction word that ran out of the first of the two words.
 *
 * The order matches the kernel indices in spu/table.h.
 */

	.text
	.global	cgov_kernels
	.align	3
cgov_kernels:
	fma	$3,$3,$4,$5	/* K_FMA:  RA * RB + RC */
	bi	$0
	fnms	$3,$3,$4,$5	/* K_FNMS: RC - RA * RB */
	bi	$0
	fms	$3,$3,$4,$5	/* K_FMS:  RA * RB - RC */
	bi	$0
	fm	$3,$3,$4	/* K_FM:   the helper product */
	bi	$0
