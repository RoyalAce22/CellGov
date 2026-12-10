/* The kernels of spu_double_fused_add: the two forms under test and the
 * dfm that gives the rounded product the addend classes are built from.
 *
 * Kernel k is the two words at cgov_kernels + 8 * k: the instruction,
 * then bi $0. A fused form takes the addend from RT, which is also its
 * result register [SPU-ISA p:209], so its kernel reads the addend in
 * $3, RA in $4 and RB in $5 and leaves the result in $3; the helper dfm
 * reads RA in $3 and RB in $4. $3 is the SPU ABI's first argument and
 * return register, so the C program calls a kernel through a function
 * pointer and reads the instruction word that ran out of the first of
 * the two words.
 *
 * The order matches the kernel indices in spu/table.h.
 */

	.text
	.global	cgov_kernels
	.align	3
cgov_kernels:
	dfma	$3,$4,$5	/* K_DFMA  */
	bi	$0
	dfnma	$3,$4,$5	/* K_DFNMA */
	bi	$0
	dfm	$3,$3,$4	/* K_DFM: the helper product */
	bi	$0
