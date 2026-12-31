//! The objects of a GPU context, by handle.
//!
//! Facts: `lv1.gpu.channel_objects.engine_classes`,
//! `lv1.gpu.channel_objects.own_object`,
//! `lv1.gpu.channel_objects.other_dma_objects`,
//! `lv1.gpu.channel_objects.reports_object`, `lv1.gpu.driver_info_block.17`,
//! `lv1.gpu.driver_info_block.18`.

use super::*;

#[test]
fn an_engine_object_has_the_class_number_that_lv1_gives_it() {
    let rows = [
        (0, Some(0x30)),
        (1, None),
        (0x3133_7000, Some(0x4097)),
        (0x3133_71C3, Some(0x3062)),
        (0x3133_7303, Some(0x39)),
        (0x3133_7808, Some(0x308A)),
        (0x3133_7A73, Some(0x309E)),
        (0x3137_AF00, Some(0x3089)),
        (0x3137_C0DE, Some(0x39)),
        // lv1's own object has no class number.
        (0xCAFE_BABE, Some(0)),
    ];
    for (handle, class) in rows {
        let number = gpu_object_class(handle).map(GpuObjectClass::number);
        assert_eq!(number, class, "{handle:#x}");
    }
}

#[test]
fn a_context_has_the_dma_objects_that_lv1_makes_and_no_handle_beside_them() {
    let rows = [
        (0x1337_807F, false),
        (0x1337_8080, true),
        (0x1337_8081, false),
        (0x1337_8085, false),
        (0x1337_8086, true),
        (0x1337_8087, false),
        (0x3133_7A73, true),
        (0x6660_41FF, false),
        (0x6660_4200, true),
        (0x6660_420F, true),
        (0x6660_4210, false),
        (0x6662_665F, false),
        (0x6662_6660, true),
        (0x6662_6661, false),
        (0xBAD6_7FFF, false),
        (0xBAD6_8000, true),
        (0xBAD6_8001, false),
        (0xFEEC_FFFF, false),
        (0xFEED_0000, true),
        (0xFEED_0001, true),
        (0xFEED_0002, false),
        (0xFEED_0003, true),
        (0xFEED_0004, true),
        (0xFEED_0005, false),
    ];
    for (handle, exists) in rows {
        assert_eq!(gpu_object_exists(handle), exists, "{handle:#x}");
    }
}
