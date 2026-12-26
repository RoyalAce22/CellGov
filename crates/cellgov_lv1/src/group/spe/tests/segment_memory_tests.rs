use super::*;
use crate::group::spe::segment_completion::fixture::{self as f, World, EA};

/// The memory of the constructed kernel's SPE.
fn spe(memory: &GuestMemory) -> SpeMemory<'_> {
    SpeMemory {
        memory,
        tables: SpeTables {
            slb: [(0, 0); 8],
            sdr: 0,
            page_sizes: 0,
        },
        translate: f::search,
        spu_areas: Vec::new(),
        entry_writes: BTreeMap::new(),
    }
}

#[test]
fn a_read_joins_the_bytes_of_each_page_and_uses_each_entry() {
    let mut world = World::new(None);
    world.store(f::FIRST_PAGE + 0xFF0, &[1; 16]);
    world.store(f::SECOND_PAGE, &[2; 16]);
    let mut spe = spe(&world.memory);
    let read = spe.read(EA | f::DESTINATION, 0x18);
    assert_eq!(read, Ok([[1; 16].as_slice(), &[2; 8]].concat()));
    let used = [
        f::entry_bytes(f::FIRST_PAGE)[0],
        f::entry_bytes(f::SECOND_PAGE)[0],
    ];
    assert_eq!(
        spe.entry_writes,
        used.map(|at| (at, 1)).into_iter().collect()
    );
    assert_eq!(spe.read(0, 0), Ok(Vec::new()));
}

#[test]
fn an_access_outside_the_memory_gives_its_reason() {
    let world = World::new(None);
    let mut spe = spe(&world.memory);
    // The constructed memory ends at 4 MB.
    let last = EA | 0x3F_FFFC;
    assert_eq!(spe.read(last, 8), Err(NO_VALUE));
    assert_eq!(spe.write(last, &[0; 8]).err(), Some(NO_STORAGE));
    assert_eq!(spe.read(u64::MAX, 2), Err(WRAPS));
    assert_eq!(
        spe.read(0, 1),
        Err(UnmodelledError::new("a constructed miss"))
    );
    // The two bytes on each side of the start of an area.
    let start = GuestAddr::new(0x20_8000);
    spe.spu_areas = ByteRange::new(start, 0x1000).into_iter().collect();
    assert_eq!(spe.read(EA | 0x20_7FFE, 2), Ok(vec![0; 2]));
    assert_eq!(spe.read(EA | 0x20_7FFF, 2), Err(SPU_AREA));
    assert_eq!(spe.write(EA | 0x20_8FFF, &[0]).err(), Some(SPU_AREA));
    assert_eq!(spe.read(EA | 0x20_9000, 2), Ok(vec![0; 2]));
}

#[test]
fn the_tables_hold_the_slb_and_the_page_table_of_the_spes_address_space() {
    use crate::group::spe::{SpeChange, SpeSlbEntry};
    let mut world = World::new(None);
    let entry = SpeSlbEntry {
        spe: f::SPE,
        index: 2,
        esid: 0x8000_0000_0800_0000,
        vsid: 0x1400,
    };
    world
        .hv
        .apply_change_unchecked(SpeChange::SlbEntrySet(entry).into());
    let mut slb = [(0, 0); 8];
    slb[2] = (entry.esid, entry.vsid);
    let table = world.hv.address_spaces().table_real(2).expect("a table");
    // The boot space has a table of 2^18 bytes, SDR1 with HTABSIZE 0, and
    // large pages of 64 KB and 1 MB [CBE-Handbook p:111 s:4.3.5.3].
    assert_eq!(
        tables(world.hv.groups(), f::SPE),
        Ok(SpeTables {
            slb,
            sdr: table,
            page_sizes: 0b1001,
        })
    );
    assert_eq!(tables(world.hv.groups(), 99), Err(NO_TABLE));
}
