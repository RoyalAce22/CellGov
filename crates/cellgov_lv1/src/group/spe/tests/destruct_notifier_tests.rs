use std::collections::BTreeMap;

use super::tests::{boot_spe, destructed, held, request};
use super::*;
use crate::group::spe::TransitionNotifier;
use crate::Hypervisor;

/// The boot SPE's notifier, with the port id 4 and the mask 1.
fn boot_notifier() -> TransitionNotifier {
    TransitionNotifier {
        spe: boot_spe().id,
        port: 4,
        mask: 1,
    }
}

/// A notifier of an SPE that the hypervisor does not destroy.
fn other_notifier() -> TransitionNotifier {
    TransitionNotifier {
        spe: 0x99,
        port: 5,
        mask: 1,
    }
}

fn with_notifiers(notifiers: &[TransitionNotifier]) -> Hypervisor {
    let mut hv = held();
    for &notifier in notifiers {
        hv.apply_change_unchecked(SpeChange::NotifierSet(notifier).into());
    }
    hv
}

/// lv1's type 1 teardown drops the port reference at +144 and stores 0
/// there [OFW-4.93 lv1 a:0x315DD0-0x315DE4], before the steps of the SPE's
/// removal [OFW-4.93 lv1 a:0x315DE8-0x315E24] and the outlets'
/// [OFW-4.93 lv1 a:0x2FB17C-0x2FB194].
#[test]
fn an_spe_with_a_notifier_answers_0_with_the_notifier_cleared_before_its_removal() {
    let mut hv = with_notifiers(&[boot_notifier()]);
    let mut expected = HypercallAnswer::lv1_status(0, []);
    expected.push_change(SpeChange::NotifierCleared(boot_spe().id));
    let rest = destructed().changes;
    assert_eq!(rest.len(), 5);
    for change in rest {
        expected.push_change(change);
    }
    assert_eq!(
        hv.dispatch(&request(boot_spe().id)),
        HypercallDisposition::Answered(expected)
    );
}

#[test]
fn after_the_destruct_no_notifier_names_the_destroyed_spe_or_its_port() {
    let mut hv = with_notifiers(&[boot_notifier()]);
    let d = hv.dispatch(&request(boot_spe().id));
    assert!(matches!(d, HypercallDisposition::Answered(_)), "{d:?}");
    let groups = hv.groups();
    assert!(groups.spe().notifiers().notifiers().is_empty());
    assert!(groups.spe().spes().spe(boot_spe().id).is_none());
    assert!(groups.spe().spes().destroyed().contains_key(&boot_spe().id));
}

#[test]
fn the_notifier_of_another_spe_is_kept() {
    let mut hv = with_notifiers(&[boot_notifier(), other_notifier()]);
    let d = hv.dispatch(&request(boot_spe().id));
    let HypercallDisposition::Answered(answer) = &d else {
        panic!("{d:?}");
    };
    assert_eq!(
        answer
            .changes
            .iter()
            .filter(
                |c| matches!(c, StateChange::Spe(s) if matches!(**s, SpeChange::NotifierCleared(_)))
            )
            .count(),
        1
    );
    assert_eq!(
        hv.groups().spe().notifiers().notifiers(),
        &BTreeMap::from([(0x99, other_notifier())])
    );
}
