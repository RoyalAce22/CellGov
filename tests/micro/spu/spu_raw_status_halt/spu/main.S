/* SPU program for spu_raw_status_halt, run on a raw SPU.
 *
 *   0x000  stop 0x3FFF, which sets each bit of the stop code
 *   0x040  a halt whose condition holds, then 14 nops: the SPU runs some
 *          instructions past a met halt, and a stop there would set P
 *
 * The stop with 0x2222 behind the nops is never reached.
 */
	.text
	.global	_start
_start:
	stop	0x3FFF

	.org	0x040
	heq	$3, $3
	.rept	14
	nop	$127
	.endr
	stop	0x2222
