/* The kernels of spu_double_pair_forms, one for each form under test.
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
	dfa	$3,$3,$4	/* K_DFA  */
	bi	$0
	dfs	$3,$3,$4	/* K_DFS  */
	bi	$0
	dfm	$3,$3,$4	/* K_DFM  */
	bi	$0
	frds	$3,$3		/* K_FRDS */
	bi	$0
