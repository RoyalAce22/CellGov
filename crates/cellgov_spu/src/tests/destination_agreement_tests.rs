use std::collections::BTreeSet;

use strum::VariantArray;

use super::operands;
use crate::instruction::{SpuInstruction, SpuInstructionKind};
use crate::observation::SpuAllowedFootprint;

const RT: u8 = 3;
const RA: u8 = 4;
const RB: u8 = 5;
const RC: u8 = 6;

/// The number of decoded SPU instruction forms.
const VARIANT_COUNT: usize = 194;

/// One instance of `kind`, with RT, RA, RB and RC in distinct registers.
///
/// The match has no wildcard arm, so a new variant does not compile
/// until it has a sample here.
fn sample(kind: SpuInstructionKind) -> SpuInstruction {
    use SpuInstruction as I;
    use SpuInstructionKind as K;
    match kind {
        K::Lqd => I::Lqd {
            rt: RT,
            ra: RA,
            imm: 0,
        },
        K::Lqx => I::Lqx {
            rt: RT,
            ra: RA,
            rb: RB,
        },
        K::Lqa => I::Lqa { rt: RT, imm: 0 },
        K::Stqd => I::Stqd {
            rt: RT,
            ra: RA,
            imm: 0,
        },
        K::Stqx => I::Stqx {
            rt: RT,
            ra: RA,
            rb: RB,
        },
        K::Stqa => I::Stqa { rt: RT, imm: 0 },
        K::Lqr => I::Lqr { rt: RT, imm: 0 },
        K::Stqr => I::Stqr { rt: RT, imm: 0 },
        K::Il => I::Il { rt: RT, imm: 0 },
        K::Ila => I::Ila { rt: RT, imm: 0 },
        K::Ilh => I::Ilh { rt: RT, imm: 0 },
        K::Ilhu => I::Ilhu { rt: RT, imm: 0 },
        K::Iohl => I::Iohl { rt: RT, imm: 0 },
        K::Fsmbi => I::Fsmbi { rt: RT, imm: 0 },
        K::A => I::A {
            rt: RT,
            ra: RA,
            rb: RB,
        },
        K::Ai => I::Ai {
            rt: RT,
            ra: RA,
            imm: 0,
        },
        K::Sf => I::Sf {
            rt: RT,
            ra: RA,
            rb: RB,
        },
        K::Avgb => I::Avgb {
            rt: RT,
            ra: RA,
            rb: RB,
        },
        K::Absdb => I::Absdb {
            rt: RT,
            ra: RA,
            rb: RB,
        },
        K::Sumb => I::Sumb {
            rt: RT,
            ra: RA,
            rb: RB,
        },
        K::Mpy => I::Mpy {
            rt: RT,
            ra: RA,
            rb: RB,
        },
        K::Mpyu => I::Mpyu {
            rt: RT,
            ra: RA,
            rb: RB,
        },
        K::Mpyi => I::Mpyi {
            rt: RT,
            ra: RA,
            imm: 0,
        },
        K::Mpyui => I::Mpyui {
            rt: RT,
            ra: RA,
            imm: 0,
        },
        K::Mpya => I::Mpya {
            rt: RT,
            ra: RA,
            rb: RB,
            rc: RC,
        },
        K::Mpyh => I::Mpyh {
            rt: RT,
            ra: RA,
            rb: RB,
        },
        K::Mpys => I::Mpys {
            rt: RT,
            ra: RA,
            rb: RB,
        },
        K::Mpyhh => I::Mpyhh {
            rt: RT,
            ra: RA,
            rb: RB,
        },
        K::Mpyhha => I::Mpyhha {
            rt: RT,
            ra: RA,
            rb: RB,
        },
        K::Mpyhhu => I::Mpyhhu {
            rt: RT,
            ra: RA,
            rb: RB,
        },
        K::Mpyhhau => I::Mpyhhau {
            rt: RT,
            ra: RA,
            rb: RB,
        },
        K::Addx => I::Addx {
            rt: RT,
            ra: RA,
            rb: RB,
        },
        K::Cg => I::Cg {
            rt: RT,
            ra: RA,
            rb: RB,
        },
        K::Cgx => I::Cgx {
            rt: RT,
            ra: RA,
            rb: RB,
        },
        K::Sfx => I::Sfx {
            rt: RT,
            ra: RA,
            rb: RB,
        },
        K::Bg => I::Bg {
            rt: RT,
            ra: RA,
            rb: RB,
        },
        K::Bgx => I::Bgx {
            rt: RT,
            ra: RA,
            rb: RB,
        },
        K::Ah => I::Ah {
            rt: RT,
            ra: RA,
            rb: RB,
        },
        K::Ahi => I::Ahi {
            rt: RT,
            ra: RA,
            imm: 0,
        },
        K::Sfh => I::Sfh {
            rt: RT,
            ra: RA,
            rb: RB,
        },
        K::Sfhi => I::Sfhi {
            rt: RT,
            ra: RA,
            imm: 0,
        },
        K::Sfi => I::Sfi {
            rt: RT,
            ra: RA,
            imm: 0,
        },
        K::And => I::And {
            rt: RT,
            ra: RA,
            rb: RB,
        },
        K::Or => I::Or {
            rt: RT,
            ra: RA,
            rb: RB,
        },
        K::Selb => I::Selb {
            rt: RT,
            ra: RA,
            rb: RB,
            rc: RC,
        },
        K::Xsbh => I::Xsbh { rt: RT, ra: RA },
        K::Xshw => I::Xshw { rt: RT, ra: RA },
        K::Xswd => I::Xswd { rt: RT, ra: RA },
        K::Clz => I::Clz { rt: RT, ra: RA },
        K::Cntb => I::Cntb { rt: RT, ra: RA },
        K::Fsmb => I::Fsmb { rt: RT, ra: RA },
        K::Fsmh => I::Fsmh { rt: RT, ra: RA },
        K::Fsm => I::Fsm { rt: RT, ra: RA },
        K::Gbb => I::Gbb { rt: RT, ra: RA },
        K::Gb => I::Gb { rt: RT, ra: RA },
        K::Gbh => I::Gbh { rt: RT, ra: RA },
        K::Ori => I::Ori {
            rt: RT,
            ra: RA,
            imm: 0,
        },
        K::Nor => I::Nor {
            rt: RT,
            ra: RA,
            rb: RB,
        },
        K::Andi => I::Andi {
            rt: RT,
            ra: RA,
            imm: 0,
        },
        K::Andc => I::Andc {
            rt: RT,
            ra: RA,
            rb: RB,
        },
        K::Orc => I::Orc {
            rt: RT,
            ra: RA,
            rb: RB,
        },
        K::Xor => I::Xor {
            rt: RT,
            ra: RA,
            rb: RB,
        },
        K::Nand => I::Nand {
            rt: RT,
            ra: RA,
            rb: RB,
        },
        K::Eqv => I::Eqv {
            rt: RT,
            ra: RA,
            rb: RB,
        },
        K::Orx => I::Orx { rt: RT, ra: RA },
        K::Andbi => I::Andbi {
            rt: RT,
            ra: RA,
            imm: 0,
        },
        K::Andhi => I::Andhi {
            rt: RT,
            ra: RA,
            imm: 0,
        },
        K::Orbi => I::Orbi {
            rt: RT,
            ra: RA,
            imm: 0,
        },
        K::Orhi => I::Orhi {
            rt: RT,
            ra: RA,
            imm: 0,
        },
        K::Xorbi => I::Xorbi {
            rt: RT,
            ra: RA,
            imm: 0,
        },
        K::Xorhi => I::Xorhi {
            rt: RT,
            ra: RA,
            imm: 0,
        },
        K::Xori => I::Xori {
            rt: RT,
            ra: RA,
            imm: 0,
        },
        K::Shufb => I::Shufb {
            rt: RT,
            ra: RA,
            rb: RB,
            rc: RC,
        },
        K::Shlqbyi => I::Shlqbyi {
            rt: RT,
            ra: RA,
            imm: 0,
        },
        K::Rotqby => I::Rotqby {
            rt: RT,
            ra: RA,
            rb: RB,
        },
        K::Rotqbyi => I::Rotqbyi {
            rt: RT,
            ra: RA,
            imm: 0,
        },
        K::Rotqmbyi => I::Rotqmbyi {
            rt: RT,
            ra: RA,
            imm: 0,
        },
        K::Shlqbi => I::Shlqbi {
            rt: RT,
            ra: RA,
            rb: RB,
        },
        K::Shlqbii => I::Shlqbii {
            rt: RT,
            ra: RA,
            imm: 0,
        },
        K::Rotqbi => I::Rotqbi {
            rt: RT,
            ra: RA,
            rb: RB,
        },
        K::Rotqbii => I::Rotqbii {
            rt: RT,
            ra: RA,
            imm: 0,
        },
        K::Rotqmbi => I::Rotqmbi {
            rt: RT,
            ra: RA,
            rb: RB,
        },
        K::Rotqmbii => I::Rotqmbii {
            rt: RT,
            ra: RA,
            imm: 0,
        },
        K::Shlqby => I::Shlqby {
            rt: RT,
            ra: RA,
            rb: RB,
        },
        K::Shlqbybi => I::Shlqbybi {
            rt: RT,
            ra: RA,
            rb: RB,
        },
        K::Rotqbybi => I::Rotqbybi {
            rt: RT,
            ra: RA,
            rb: RB,
        },
        K::Rotqmby => I::Rotqmby {
            rt: RT,
            ra: RA,
            rb: RB,
        },
        K::Rotqmbybi => I::Rotqmbybi {
            rt: RT,
            ra: RA,
            rb: RB,
        },
        K::Shl => I::Shl {
            rt: RT,
            ra: RA,
            rb: RB,
        },
        K::Shli => I::Shli {
            rt: RT,
            ra: RA,
            imm: 0,
        },
        K::Rotmi => I::Rotmi {
            rt: RT,
            ra: RA,
            imm: 0,
        },
        K::Rotmai => I::Rotmai {
            rt: RT,
            ra: RA,
            imm: 0,
        },
        K::Rot => I::Rot {
            rt: RT,
            ra: RA,
            rb: RB,
        },
        K::Roti => I::Roti {
            rt: RT,
            ra: RA,
            imm: 0,
        },
        K::Rotm => I::Rotm {
            rt: RT,
            ra: RA,
            rb: RB,
        },
        K::Rotma => I::Rotma {
            rt: RT,
            ra: RA,
            rb: RB,
        },
        K::Shlh => I::Shlh {
            rt: RT,
            ra: RA,
            rb: RB,
        },
        K::Shlhi => I::Shlhi {
            rt: RT,
            ra: RA,
            imm: 0,
        },
        K::Roth => I::Roth {
            rt: RT,
            ra: RA,
            rb: RB,
        },
        K::Rothi => I::Rothi {
            rt: RT,
            ra: RA,
            imm: 0,
        },
        K::Rothm => I::Rothm {
            rt: RT,
            ra: RA,
            rb: RB,
        },
        K::Rothmi => I::Rothmi {
            rt: RT,
            ra: RA,
            imm: 0,
        },
        K::Rotmah => I::Rotmah {
            rt: RT,
            ra: RA,
            rb: RB,
        },
        K::Rotmahi => I::Rotmahi {
            rt: RT,
            ra: RA,
            imm: 0,
        },
        K::Cbd => I::Cbd {
            rt: RT,
            ra: RA,
            imm: 0,
        },
        K::Cbx => I::Cbx {
            rt: RT,
            ra: RA,
            rb: RB,
        },
        K::Chd => I::Chd {
            rt: RT,
            ra: RA,
            imm: 0,
        },
        K::Chx => I::Chx {
            rt: RT,
            ra: RA,
            rb: RB,
        },
        K::Cwd => I::Cwd {
            rt: RT,
            ra: RA,
            imm: 0,
        },
        K::Cwx => I::Cwx {
            rt: RT,
            ra: RA,
            rb: RB,
        },
        K::Cdd => I::Cdd {
            rt: RT,
            ra: RA,
            imm: 0,
        },
        K::Cdx => I::Cdx {
            rt: RT,
            ra: RA,
            rb: RB,
        },
        K::Ceq => I::Ceq {
            rt: RT,
            ra: RA,
            rb: RB,
        },
        K::Ceqi => I::Ceqi {
            rt: RT,
            ra: RA,
            imm: 0,
        },
        K::Ceqbi => I::Ceqbi {
            rt: RT,
            ra: RA,
            imm: 0,
        },
        K::Ceqb => I::Ceqb {
            rt: RT,
            ra: RA,
            rb: RB,
        },
        K::Ceqh => I::Ceqh {
            rt: RT,
            ra: RA,
            rb: RB,
        },
        K::Ceqhi => I::Ceqhi {
            rt: RT,
            ra: RA,
            imm: 0,
        },
        K::Cgtb => I::Cgtb {
            rt: RT,
            ra: RA,
            rb: RB,
        },
        K::Cgtbi => I::Cgtbi {
            rt: RT,
            ra: RA,
            imm: 0,
        },
        K::Cgth => I::Cgth {
            rt: RT,
            ra: RA,
            rb: RB,
        },
        K::Cgthi => I::Cgthi {
            rt: RT,
            ra: RA,
            imm: 0,
        },
        K::Cgt => I::Cgt {
            rt: RT,
            ra: RA,
            rb: RB,
        },
        K::Clgtb => I::Clgtb {
            rt: RT,
            ra: RA,
            rb: RB,
        },
        K::Clgtbi => I::Clgtbi {
            rt: RT,
            ra: RA,
            imm: 0,
        },
        K::Clgth => I::Clgth {
            rt: RT,
            ra: RA,
            rb: RB,
        },
        K::Clgthi => I::Clgthi {
            rt: RT,
            ra: RA,
            imm: 0,
        },
        K::Clgti => I::Clgti {
            rt: RT,
            ra: RA,
            imm: 0,
        },
        K::Cgti => I::Cgti {
            rt: RT,
            ra: RA,
            imm: 0,
        },
        K::Clgt => I::Clgt {
            rt: RT,
            ra: RA,
            rb: RB,
        },
        K::Br => I::Br { offset: 0 },
        K::Brsl => I::Brsl { rt: RT, offset: 0 },
        K::Bra => I::Bra { address: 0 },
        K::Brasl => I::Brasl { rt: RT, address: 0 },
        K::Brz => I::Brz { rt: RT, offset: 0 },
        K::Brnz => I::Brnz { rt: RT, offset: 0 },
        K::Bi => I::Bi {
            ra: RA,
            d: false,
            e: false,
        },
        K::Iret => I::Iret {
            ra: RA,
            d: false,
            e: false,
        },
        K::Bisl => I::Bisl {
            rt: RT,
            ra: RA,
            d: false,
            e: false,
        },
        K::Bisled => I::Bisled {
            rt: RT,
            ra: RA,
            d: false,
            e: false,
        },
        K::Brhnz => I::Brhnz { rt: RT, offset: 0 },
        K::Brhz => I::Brhz { rt: RT, offset: 0 },
        K::Biz => I::Biz {
            rt: RT,
            ra: RA,
            d: false,
            e: false,
        },
        K::Binz => I::Binz {
            rt: RT,
            ra: RA,
            d: false,
            e: false,
        },
        K::Bihz => I::Bihz {
            rt: RT,
            ra: RA,
            d: false,
            e: false,
        },
        K::Bihnz => I::Bihnz {
            rt: RT,
            ra: RA,
            d: false,
            e: false,
        },
        K::Rdch => I::Rdch { rt: RT, channel: 0 },
        K::Wrch => I::Wrch { channel: 0, rt: RT },
        K::Rchcnt => I::Rchcnt { rt: RT, channel: 0 },
        K::Nop => I::Nop { rt: RT },
        K::Lnop => I::Lnop,
        K::Hbr => I::Hbr {
            p: false,
            ra: RA,
            ro: 0,
        },
        K::Hbra => I::Hbra { ro: 0, target: 0 },
        K::Hbrr => I::Hbrr { ro: 0, offset: 0 },
        K::Sync => I::Sync { c: false },
        K::Dsync => I::Dsync,
        K::Heq => I::Heq { ra: RA, rb: RB },
        K::Heqi => I::Heqi { ra: RA, imm: 0 },
        K::Hgt => I::Hgt { ra: RA, rb: RB },
        K::Hgti => I::Hgti { ra: RA, imm: 0 },
        K::Hlgt => I::Hlgt { ra: RA, rb: RB },
        K::Hlgti => I::Hlgti { ra: RA, imm: 0 },
        K::Stop => I::Stop { signal: 0 },
        K::Stopd => I::Stopd,
        K::Mfspr => I::Mfspr { rt: RT, sa: 0 },
        K::Mtspr => I::Mtspr { sa: 0, rt: RT },
        K::Fa => I::Fa {
            rt: RT,
            ra: RA,
            rb: RB,
        },
        K::Fs => I::Fs {
            rt: RT,
            ra: RA,
            rb: RB,
        },
        K::Fm => I::Fm {
            rt: RT,
            ra: RA,
            rb: RB,
        },
        K::Fma => I::Fma {
            rt: RT,
            ra: RA,
            rb: RB,
            rc: RC,
        },
        K::Fms => I::Fms {
            rt: RT,
            ra: RA,
            rb: RB,
            rc: RC,
        },
        K::Fnms => I::Fnms {
            rt: RT,
            ra: RA,
            rb: RB,
            rc: RC,
        },
        K::Frest => I::Frest { rt: RT, ra: RA },
        K::Frsqest => I::Frsqest { rt: RT, ra: RA },
        K::Fi => I::Fi {
            rt: RT,
            ra: RA,
            rb: RB,
        },
        K::Csflt => I::Csflt {
            rt: RT,
            ra: RA,
            imm: 0,
        },
        K::Cflts => I::Cflts {
            rt: RT,
            ra: RA,
            imm: 0,
        },
        K::Cuflt => I::Cuflt {
            rt: RT,
            ra: RA,
            imm: 0,
        },
        K::Cfltu => I::Cfltu {
            rt: RT,
            ra: RA,
            imm: 0,
        },
        K::Fceq => I::Fceq {
            rt: RT,
            ra: RA,
            rb: RB,
        },
        K::Fcmeq => I::Fcmeq {
            rt: RT,
            ra: RA,
            rb: RB,
        },
        K::Fcgt => I::Fcgt {
            rt: RT,
            ra: RA,
            rb: RB,
        },
        K::Fcmgt => I::Fcmgt {
            rt: RT,
            ra: RA,
            rb: RB,
        },
        K::Dfa => I::Dfa {
            rt: RT,
            ra: RA,
            rb: RB,
        },
        K::Dfs => I::Dfs {
            rt: RT,
            ra: RA,
            rb: RB,
        },
        K::Dfm => I::Dfm {
            rt: RT,
            ra: RA,
            rb: RB,
        },
        K::Dfma => I::Dfma {
            rt: RT,
            ra: RA,
            rb: RB,
        },
        K::Dfms => I::Dfms {
            rt: RT,
            ra: RA,
            rb: RB,
        },
        K::Dfnms => I::Dfnms {
            rt: RT,
            ra: RA,
            rb: RB,
        },
        K::Dfnma => I::Dfnma {
            rt: RT,
            ra: RA,
            rb: RB,
        },
        K::Frds => I::Frds { rt: RT, ra: RA },
        K::Fesd => I::Fesd { rt: RT, ra: RA },
        K::Fscrwr => I::Fscrwr { ra: RA },
        K::Fscrrd => I::Fscrrd { rt: RT },
    }
}

#[test]
fn footprint_register_equals_timing_destination_for_every_variant() {
    let samples: Vec<(SpuInstructionKind, SpuInstruction)> = SpuInstructionKind::VARIANTS
        .iter()
        .map(|&kind| (kind, sample(kind)))
        .collect();
    assert_eq!(samples.len(), VARIANT_COUNT);
    for (kind, insn) in &samples {
        assert_eq!(SpuInstructionKind::from(insn), *kind);
        let (destination, _) = operands(insn);
        assert!(
            matches!(destination, None | Some(RT)),
            "{kind:?} timing destination {destination:?}"
        );
        let expected: BTreeSet<u8> = destination.into_iter().collect();
        assert_eq!(
            SpuAllowedFootprint::for_instruction(insn).registers,
            expected,
            "{kind:?}"
        );
    }
}
