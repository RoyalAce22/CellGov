/* The kernels of spu_float_pair_forms, one for each form under test.
 *
 * Kernel k is the two words at cgov_kernels + 8 * k: the instruction
 * under test, then bi $0. It reads RA in $3 and RB in $4 and leaves its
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
	fa	$3,$3,$4	/* K_FA    */
	bi	$0
	fs	$3,$3,$4	/* K_FS    */
	bi	$0
	fm	$3,$3,$4	/* K_FM    */
	bi	$0
	fceq	$3,$3,$4	/* K_FCEQ  */
	bi	$0
	fcmeq	$3,$3,$4	/* K_FCMEQ */
	bi	$0
	fcgt	$3,$3,$4	/* K_FCGT  */
	bi	$0
	fcmgt	$3,$3,$4	/* K_FCMGT */
	bi	$0
