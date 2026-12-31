/* SPU program for spu_raw_status_restart, run on a raw SPU.
 *
 * Five entries, 0x40 bytes apart from _start:
 *
 *   0x000  stop 0x3FFF, which sets each bit of the stop code
 *   0x040  a branch to itself
 *   0x080  a read of SPU_RdInMbox, which no store fills
 *   0x0C0  a halt whose condition holds
 *   0x100  an unassigned instruction word
 *
 * The stop with 0x2222 behind the last three is never reached.
 */
	.text
	.global	_start
_start:
	stop	0x3FFF

	.org	0x040
spin:
	br	spin

	.org	0x080
	rdch	$3, $ch29
	stop	0x2222

	.org	0x0C0
	heq	$3, $3
	stop	0x2222

	.org	0x100
	.long	0x90000000
	stop	0x2222
