/* cgov_run: run one SPU instruction word on chosen operand quadwords.
 *
 *   void cgov_run(const cgq in[4], cgq *out, unsigned int word);
 *     $3 = the four input quadwords, $4 = the result, $5 = the word.
 *
 * Every instruction under test is built with the pinned register fields
 * RA = $70, RB = $71, RC = $72 and RT = $73, so one runner covers every
 * form: the four input quadwords are loaded into those registers, the
 * word is executed, and $73 is stored. A destructive form (RT is also a
 * source) reads the fourth input quadword.
 *
 * The word is written into a quadword of local store together with
 * "bi $lr" (0x35000000), and sync separates the store from the fetch, as
 * SPU-ISA section 13.5 "Self-Modifying Code" [SPU-ISA p:256] requires.
 * The pinned registers are saved and restored around the call, so the
 * runner holds no assumption about which registers the compiler keeps
 * live across a call.
 */
    .text
    .global cgov_run
    .type   cgov_run, @function
cgov_run:
    ila     $9, cgov_run_save
    stqd    $70, 0($9)
    stqd    $71, 16($9)
    stqd    $72, 32($9)
    stqd    $73, 48($9)
    stqd    $79, 64($9)
    lqa     $6, cgov_run_ctl        /* [A0 A1 A2 A3 B0 B1 B2 B3 0 ...] */
    ilhu    $7, 0x3500              /* bi $lr in every word */
    shufb   $8, $5, $7, $6          /* [word, bi $lr, 0, 0] */
    ila     $10, cgov_run_stub
    stqd    $8, 0($10)
    sync                            /* the store is visible to the fetch */
    lqd     $70, 0($3)              /* RA */
    lqd     $71, 16($3)             /* RB */
    lqd     $72, 32($3)             /* RC */
    lqd     $73, 48($3)             /* RT input */
    ori     $79, $lr, 0
    bisl    $lr, $10                /* the instruction under test */
    stqd    $73, 0($4)
    ori     $lr, $79, 0
    lqd     $70, 0($9)
    lqd     $71, 16($9)
    lqd     $72, 32($9)
    lqd     $73, 48($9)
    lqd     $79, 64($9)
    bi      $lr
    .size   cgov_run, .-cgov_run

    .data
    .balign 16
cgov_run_ctl:
    .byte 0x00,0x01,0x02,0x03,0x10,0x11,0x12,0x13
    .byte 0x80,0x80,0x80,0x80,0x80,0x80,0x80,0x80
    .balign 16
cgov_run_stub:
    .space 16
    .balign 16
cgov_run_save:
    .space 80
