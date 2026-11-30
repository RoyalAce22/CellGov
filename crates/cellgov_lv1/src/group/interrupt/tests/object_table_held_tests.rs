use super::support::boot_objects_below;
use super::*;
use cellgov_ps3_abi::lv1::spe::GAME_OS_SPE_CALLS;

fn boot_spe() -> cellgov_ps3_abi::lv1::spe::GameOsSpeCall {
    GAME_OS_SPE_CALLS[0].calls[0]
}

#[test]
fn each_held_object_gives_its_class() {
    let spe = boot_spe();
    let top = spe.outlets.into_iter().max().expect("an outlet");
    let boot = boot_objects_below(spe.id.max(top) + 1);
    let table = boot.table();
    let port = *boot.ports.ports().keys().next().expect("a boot port");
    let vas_id = game_os_boot_vas_id("4.93").expect("the boot vas id");
    let ppe_id = game_os_logical_ppe_id("4.93").expect("the logical PPE id");
    let held_spe = boot.spes.spe(spe.id).expect("the boot SPE");
    assert_eq!(table.held("4.93", spe.id), Some(HeldObject::Spe(held_spe)));
    assert_eq!(table.held("4.93", port), Some(HeldObject::Port));
    assert_eq!(table.held("4.93", spe.outlets[0]), Some(HeldObject::Outlet));
    assert_eq!(table.held("4.93", vas_id), Some(HeldObject::AddressSpace));
    assert_eq!(table.held("4.93", ppe_id), Some(HeldObject::LogicalPpe));
    assert_eq!(table.held("4.92", ppe_id), None);
    assert_eq!(table.held("4.93", u64::MAX), None);
}

#[test]
fn a_released_id_gives_released() {
    let spe = boot_spe();
    let top = spe.outlets.into_iter().max().expect("an outlet");
    let mut boot = boot_objects_below(spe.id.max(top) + 1);
    boot.ports.destruct_outlet(spe.outlets[2]);
    assert_eq!(
        boot.table().held("4.93", spe.outlets[2]),
        Some(HeldObject::Released)
    );
}
