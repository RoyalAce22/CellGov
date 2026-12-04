//! SPR selector decoding (XER / VRSAVE / TB) and CR move / logical forms.

use super::table::{assert_rows_decode, DecodeRow};
use super::*;

fn decode_cases() -> Vec<DecodeRow> {
    // SPR=18 (DSISR) is privileged both ways.
    let mtspr_dsisr: u32 =
        (31u32 << 26) | (3u32 << 21) | (18u32 << 16) | (0u32 << 11) | (467u32 << 1);
    vec![
        // SPR=1 reads XER. Canonical encoding: ra=1, rb=0 (low half
        // ahead of high half per the XFX split).
        (
            "mfspr r5, 1",
            (31u32 << 26) | (5u32 << 21) | (1u32 << 16) | (339u32 << 1),
            PpuInstruction::Mfxer { rt: 5 },
        ),
        (
            "mtspr 18, r3",
            mtspr_dsisr,
            PpuInstruction::PpePrivileged { raw: mtspr_dsisr },
        ),
        // SPR=1 writes XER.
        (
            "mtspr 1, r7",
            (31u32 << 26) | (7u32 << 21) | (1u32 << 16) | (467u32 << 1),
            PpuInstruction::Mtxer { rs: 7 },
        ),
        // SPR=256: half-swap encodes as rb=8 (high5), ra=0 (low5).
        // 0x7c0042a6 is the word retail code uses for `mfvrsave r0` --
        // pinning the real-world site, and no synthetic encoding.
        (
            "mfvrsave r0",
            0x7c00_42a6,
            PpuInstruction::Mfvrsave { rt: 0 },
        ),
        // 0x7c0043a6 is the word retail code uses for `mtvrsave r0` --
        // the paired write to VRSAVE.
        (
            "mtvrsave r0",
            0x7c00_43a6,
            PpuInstruction::Mtvrsave { rs: 0 },
        ),
        // PowerPC `crnot Bx, By` mnemonic decomposes into
        // `crnor Bx, By, By`; this row is the self-alias case
        // (BA == BB).
        // Encoding: OP=19 | BT=30 | BA=29 | BB=29 | XO=33 | 0
        (
            "crnor cr30, cr29, cr29",
            0x4FDD_E842,
            PpuInstruction::Crnor {
                bt: 30,
                ba: 29,
                bb: 29,
            },
        ),
        // BF=5 at bits 6..9, BFA=2 at bits 11..14, XO=0.
        (
            "mcrf 5, 2",
            (19u32 << 26) | (5u32 << 23) | (2u32 << 18),
            PpuInstruction::Mcrf { crfd: 5, crfs: 2 },
        ),
        // Primary 31, XO=371, TBR=268.
        // TBR field uses the SPR swap: spr_raw = (rb<<5)|ra, so TBR=268
        // encodes as rb = 268>>5 = 8, ra = 268 & 0x1F = 12.
        (
            "mftb r3",
            (31u32 << 26) | (3u32 << 21) | (12u32 << 16) | (8u32 << 11) | (371u32 << 1),
            PpuInstruction::Mftb { rt: 3 },
        ),
        // TBR=269 -> rb = 269>>5 = 8, ra = 269 & 0x1F = 13.
        (
            "mftbu r3",
            (31u32 << 26) | (3u32 << 21) | (13u32 << 16) | (8u32 << 11) | (371u32 << 1),
            PpuInstruction::Mftbu { rt: 3 },
        ),
        // [PPC-Book2 p:30 s:4.2] mfspr RT, 268/269 is an alternate
        // spelling of mftb / mftbu. The XFX half-swap encodes SPR=268
        // as ra=12 (low 5 bits), rb=8 (high 5 bits), which assembles
        // to (rb << 5) | ra = 0x10C = 268. SPR=269 -> ra=13, rb=8.
        (
            "mfspr r3, 268",
            (31u32 << 26)
                | (3u32 << 21)
                | (12u32 << 16) // SPR low half
                | (8u32 << 11)  // SPR high half
                | (339u32 << 1),
            PpuInstruction::Mftb { rt: 3 },
        ),
        (
            "mfspr r3, 269",
            (31u32 << 26) | (3u32 << 21) | (13u32 << 16) | (8u32 << 11) | (339u32 << 1),
            PpuInstruction::Mftbu { rt: 3 },
        ),
        // mfocrf shares XO 19 with mfcr, distinguished by PPC bit 11
        // (raw bit 20) being set.
        (
            "mfocrf r3, 0x80",
            (31u32 << 26)
                | (3u32 << 21)
                | (1u32 << 20) // bit 20 set => mfocrf
                | (0x80u32 << 12)
                | (19u32 << 1),
            PpuInstruction::Mfocrf { rt: 3, crm: 0x80 },
        ),
        // With bit 20 clear, the same encoding decodes to Mfcr.
        (
            "mfcr r3",
            (31u32 << 26) | (3u32 << 21) | (19u32 << 1),
            PpuInstruction::Mfcr { rt: 3 },
        ),
        // mtocrf shares XO 144 with mtcrf, distinguished by PPC bit 11
        // (raw bit 20) being set. Semantics differ -- one-hot CRM
        // selects a single field. Routes to a typed Mtocrf variant
        // so the executor handles the one-field semantic distinctly.
        (
            "mtocrf 0x80, r3",
            (31u32 << 26)
                | (3u32 << 21)
                | (1u32 << 20) // bit 20 set => mtocrf
                | (0x80u32 << 12)
                | (144u32 << 1),
            PpuInstruction::Mtocrf { rs: 3, crm: 0x80 },
        ),
        // With bit 20 clear, the same encoding decodes to Mtcrf.
        (
            "mtcrf 0x80, r3",
            (31u32 << 26) | (3u32 << 21) | (0x80u32 << 12) | (144u32 << 1),
            PpuInstruction::Mtcrf { rs: 3, crm: 0x80 },
        ),
    ]
}

#[test]
fn spr_and_cr_encodings_decode_to_named_variants() {
    assert_rows_decode(&decode_cases());
}
