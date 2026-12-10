/* The kernels of spu_float_convert_forms: one for every scale of every
 * form under test, 4 x 128 of them, in the form order of spu/table.h
 * (csflt, cuflt, cflts, cfltu) and by rising scale inside a form.
 *
 * Kernel k is the two words at cgov_kernels + 8 * k: the instruction,
 * then bi $0. It reads RA in $3 and leaves its result in $3, the SPU
 * ABI's first argument and return registers, so the C program calls it
 * through a function pointer and reads the instruction word that ran --
 * with its immediate field -- out of the first of the two words.
 *
 * The assembler takes the scale, not the field, and encodes 155 minus
 * the scale for csflt and cuflt and 173 minus it for cflts and cfltu
 * [SPU-ISA p:220] [SPU-ISA p:221].
 */

	.text
	.global	cgov_kernels
	.align	3
cgov_kernels:
	cgf_scale = 0
	.rept	128
	csflt	$3,$3,cgf_scale
	bi	$0
	cgf_scale = cgf_scale + 1
	.endr

	cgf_scale = 0
	.rept	128
	cuflt	$3,$3,cgf_scale
	bi	$0
	cgf_scale = cgf_scale + 1
	.endr

	cgf_scale = 0
	.rept	128
	cflts	$3,$3,cgf_scale
	bi	$0
	cgf_scale = cgf_scale + 1
	.endr

	cgf_scale = 0
	.rept	128
	cfltu	$3,$3,cgf_scale
	bi	$0
	cgf_scale = cgf_scale + 1
	.endr
