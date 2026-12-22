/* SPU program for spu_raw_decrementer_start, run once on each raw SPU.
 * Each word goes to the preferred slot of the quadword named.
 *
 * 0x2000  the decrementer at the first instruction
 * 0x2010  the decrementer read again at once
 * 0x2020  the event mask the SPU starts with
 * 0x2030  the SPU_RdEventStat count with only Tm enabled
 * 0x2040  the decrementer after a short spin
 * 0x2050  a control: the count with only Tm enabled, after a decrementer
 *         written 1 passed zero with the mask clear
 * 0x2060  the status read when that count is not 0 (else 0)
 *
 * The PPU stores how to leave the SPE at 0x3000: 0 leaves a Tm event
 * pending, and 1 leaves the count running down from 0x12345678.
 */
	.text
	.global	_start
_start:
	rdch	$3, $ch8
	rdch	$4, $ch8
	stqa	$3, 0x2000
	stqa	$4, 0x2010
	rdch	$3, $ch1
	stqa	$3, 0x2020
	il	$10, 0x20
	wrch	$ch1, $10
	rchcnt	$3, $ch0
	stqa	$3, 0x2030
	il	$20, 0x1000
1:
	ai	$20, $20, -1
	brnz	$20, 1b
	rdch	$3, $ch8
	stqa	$3, 0x2040

	/* The control. */
	il	$11, 0
	il	$12, -1
	il	$13, 1
	wrch	$ch1, $11
	wrch	$ch2, $12
	wrch	$ch7, $13
	il	$20, 0x1000
2:
	ai	$20, $20, -1
	brnz	$20, 2b
	wrch	$ch1, $10
	rchcnt	$3, $ch0
	stqa	$3, 0x2050
	il	$4, 0
	brz	$3, 3f
	rdch	$4, $ch0
3:
	stqa	$4, 0x2060
	wrch	$ch1, $11
	wrch	$ch2, $12

	lqa	$5, 0x3000
	brnz	$5, 5f
	wrch	$ch7, $13
	il	$20, 0x1000
4:
	ai	$20, $20, -1
	brnz	$20, 4b
	stop	0x2001
5:
	ilhu	$6, 0x1234
	iohl	$6, 0x5678
	wrch	$ch7, $6
	stop	0x2001
