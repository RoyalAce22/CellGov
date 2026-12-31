use super::*;
use crate::census_support;
use crate::cli::parse::{Command, DevCommand};
use cellgov_lv1::SectorSource;
use cellgov_testkit::scratch::scratch_labeled;

const PUP_355: &str = "334e60a4ef5843a688c1c6aebf0951c3259429233c7a5aca5a24f0edad78a192";

fn args(pup_sha256: &str, fw: &str, output_dir: PathBuf) -> RepositoryCensusArgs {
    RepositoryCensusArgs {
        path: "kernel.elf".into(),
        fw: fw.to_string(),
        pup_sha256: pup_sha256.to_string(),
        dev_flash: None,
        empty_dev_flash2: false,
        dev_flash3: false,
        dev_hdd0: None,
        output_dir,
        max_steps: 100,
        guest_output: Default::default(),
        log: Default::default(),
    }
}

fn muted() -> StderrSink {
    let guest = GuestOutput::muted();
    StderrSink { guest }
}

#[test]
fn repository_census_accepts_the_vfs_root_and_parses_its_arguments() {
    let argv: Vec<String> = [
        "cellgov",
        "--vfs-root",
        "store/dev_hdd0",
        "dev",
        "repository-census",
        "kernel.elf",
        "--fw",
        "3.55",
        "--pup-sha256",
        PUP_355,
        "--dev-flash",
        "store/dev_flash",
        "--output-dir",
        "archive",
        "--max-steps",
        "4000",
        "--empty-dev-flash2",
        "--dev-flash3",
        "--dev-hdd0",
        "trees/dev_hdd0",
    ]
    .into_iter()
    .map(str::to_string)
    .collect();
    let cli = crate::cli::parse::try_parse(&argv).expect("census invocation parses");
    assert_eq!(crate::cli::parse::global_refusal(&cli), None);
    let Command::Dev(DevCommand::RepositoryCensus(args)) = cli.command else {
        panic!("invocation did not parse as dev repository-census");
    };
    assert_eq!(args.path, PathBuf::from("kernel.elf"));
    assert_eq!(args.fw, "3.55");
    assert_eq!(args.pup_sha256, PUP_355);
    assert_eq!(args.dev_flash, Some(PathBuf::from("store/dev_flash")));
    assert!(args.empty_dev_flash2 && args.dev_flash3);
    assert_eq!(args.dev_hdd0, Some(PathBuf::from("trees/dev_hdd0")));
    assert_eq!(args.output_dir, PathBuf::from("archive"));
    assert_eq!(args.max_steps, 4000);

    let (flash2, flash3) = ("--empty-dev-flash2", "--dev-flash3");
    let hdd0 = ["--dev-hdd0", "trees/dev_hdd0"];
    let rows = [
        ("--output-dir", 12, vec![]),
        ("--dev-flash", 10, vec![flash3, hdd0[0], hdd0[1]]),
        ("--dev-flash", 10, vec![flash2, hdd0[0], hdd0[1]]),
        ("--dev-flash", 10, vec![flash2, flash3]),
    ];
    for (needed, at, absent) in rows {
        let mut without = argv.clone();
        assert_eq!(without.drain(at..at + 2).next().as_deref(), Some(needed));
        without.retain(|arg| !absent.contains(&arg.as_str()));
        let error = crate::cli::parse::try_parse(&without).expect_err(needed);
        assert_eq!(
            error.kind(),
            clap::error::ErrorKind::MissingRequiredArgument,
            "{needed}: {error}"
        );
    }
}

#[test]
fn the_emitter_refuses_a_pup_missing_from_the_archive_before_booting() {
    let missing = "00".repeat(32);
    assert!(matches!(
        emit(
            &muted(),
            &args(&missing, "3.55", "archive".into()),
            &[],
            std::io::sink()
        ),
        Err(RepositoryCensusError::Extraction(ExtractionError::UnknownPup { pup_sha256 }))
            if pup_sha256 == missing
    ));
}

#[test]
fn the_emitter_refuses_an_elf_that_is_not_its_pups_committed_kernel_and_writes_nothing() {
    let output = scratch_labeled("repository_census_wrong_kernel");
    let result = emit(
        &muted(),
        &args(PUP_355, "3.55", output.as_ref().to_path_buf()),
        b"not a kernel",
        std::io::sink(),
    );
    assert!(matches!(
        result,
        Err(RepositoryCensusError::Kernel(CommittedKernelError::Verdict(
            archive::KernelElfError::KernelMismatch { pup_sha256, .. }
        )))
            if pup_sha256 == PUP_355
    ));
    assert!(
        !output.join(REPOSITORY_READ.file()).exists(),
        "a refused kernel writes no rows"
    );
}

#[test]
fn the_emitter_refuses_a_pup_with_no_kernel_row_and_writes_nothing() {
    let pup = census_support::pup_with_no_kernel_row();
    let output = scratch_labeled("repository_census_no_kernel_row");
    let error = emit(
        &muted(),
        &args(&pup.pup_sha256, &pup.fw, output.as_ref().to_path_buf()),
        b"not a kernel",
        std::io::sink(),
    )
    .unwrap_err();
    census_support::assert_no_kernel_row_message(&error, &pup);
    assert!(matches!(
        &error,
        RepositoryCensusError::Kernel(kernel) if census_support::is_no_kernel_row(kernel, &pup)
    ));
    assert!(
        !output.join(REPOSITORY_READ.file()).exists(),
        "a PUP with no kernel row writes no rows"
    );
}

#[test]
fn the_emitter_refuses_a_dev_flash_tree_of_another_pup_and_writes_nothing() {
    let tree = scratch_labeled("repository_census_dev_flash");
    let output = scratch_labeled("repository_census_dev_flash_output");
    let of_tree = || {
        let mut args = args(PUP_355, "3.55", output.as_ref().to_path_buf());
        args.dev_flash = Some(tree.as_ref().to_path_buf());
        emit(&muted(), &args, b"not a kernel", std::io::sink()).unwrap_err()
    };
    assert!(matches!(
        of_tree(),
        RepositoryCensusError::DevFlashManifest(FirmwareVerifyError::NoManifest { .. })
    ));
    let other = "11".repeat(32);
    // The tree of the right PUP gets to the check of the kernel.
    for (pup, refused) in [(other.as_str(), true), (PUP_355, false)] {
        let manifest = format!(
            "format_version = 2\n[firmware]\nimage_version = \"0x0\"\nversion = \"4.93\"\n\
             pup_sha256 = \"{pup}\"\n"
        );
        std::fs::write(tree.join("firmware.toml"), manifest).unwrap();
        let error = of_tree();
        match refused {
            true => assert_eq!(
                error.to_string(),
                format!(
                    "--dev-flash holds firmware 4.93 of PUP {other}, and --pup-sha256 is {PUP_355}"
                )
            ),
            false => assert!(matches!(error, RepositoryCensusError::Kernel(_)), "{error}"),
        }
    }
    assert!(
        !output.join(REPOSITORY_READ.file()).exists(),
        "a refused tree writes no rows"
    );
}

#[test]
fn the_dev_flash3_volume_comes_from_the_tree_beside_dev_flash_and_is_never_empty() {
    let entry = scratch_labeled("repository_census_dev_flash3");
    let mut args = args(PUP_355, "3.55", "archive".into());
    args.dev_flash = Some(entry.join("dev_flash"));
    std::fs::create_dir_all(entry.join("dev_flash/d")).unwrap();
    let without = volumes(&args).unwrap();
    assert!(without.dev_flash.is_some() && without.dev_flash3.is_none());

    args.dev_flash3 = true;
    let tree = entry.join("dev_flash3");
    let refusal = format!(
        "/dev_flash3 volume: no file of /dev_flash3 at {}; install the firmware again with \
         `cellgov firmware install <PS3UPDAT.PUP> --force`, which reports whether the PUP carries \
         a dev_flash3_* package",
        tree.display()
    );
    let message = || volumes(&args).map(|_| ()).unwrap_err().to_string();
    assert_eq!(message(), refusal, "no tree");
    std::fs::create_dir_all(tree.join("d")).unwrap();
    assert_eq!(message(), refusal, "a tree with no file");
    std::fs::write(tree.join("d/file"), b"file").unwrap();
    let volume = FlashVolume::of_dev_flash3_tree(&tree).unwrap();
    // The second path names the same tree, and ends with no name.
    for dev_flash in ["dev_flash", "dev_flash/d/.."] {
        args.dev_flash = Some(entry.join(dev_flash));
        let services = volumes(&args).unwrap();
        let identity = services.dev_flash3.unwrap().identity();
        assert_eq!(identity, volume.identity(), "{dev_flash}");
    }
}

#[test]
fn the_volumes_of_the_disk_come_with_the_option_of_the_dev_hdd0_tree() {
    let entry = scratch_labeled("repository_census_dev_hdd0");
    let mut args = args(PUP_355, "3.55", "archive".into());
    let without = volumes(&args).unwrap();
    assert!(without.dev_hdd0.is_none() && without.dev_hdd1.is_none());
    let tree = entry.join("dev_hdd0");
    args.dev_hdd0 = Some(tree.clone());
    let message = volumes(&args).map(|_| ()).unwrap_err().to_string();
    let refusal = format!("/dev_hdd0 volume: list {}: ", tree.display());
    assert!(message.starts_with(&refusal), "{message}");
    std::fs::create_dir_all(tree.join("game")).unwrap();
    let services = volumes(&args).unwrap();
    let volume = DiskVolume::of_tree(&tree).unwrap();
    assert_eq!(services.dev_hdd0.unwrap().identity(), volume.identity());
    let empty = CacheVolume::empty();
    assert_eq!(services.dev_hdd1.unwrap().identity(), empty.identity());
}

#[test]
fn a_missing_table_loads_as_no_rows() {
    let output = scratch_labeled("repository_census_missing");
    assert_eq!(
        load_existing(&output.join(REPOSITORY_READ.file())).expect("load"),
        Vec::new()
    );
}

fn bi_rgntotal() -> cellgov_ps3_abi::lv1::repository::RepositoryKey {
    cellgov_ps3_abi::lv1::repository::RepositoryKey {
        lpar: 2,
        n1: 0x6269_0000,
        n2: 0x7267_6e74_6f74_616c,
        n3: 0,
        n4: 0,
    }
}

fn boot_stopped_by(stop: KernelRunStop) -> KernelRun {
    KernelRun {
        steps: 100,
        stop,
        missing_sectors: None,
        sector_identities: Vec::new(),
        segment_service: None,
        refused_segments: Vec::new(),
        repository_reads: vec![cellgov_lv1::RepositoryRead {
            key: bi_rgntotal(),
            values: None,
            basis: cellgov_lv1::ReadBasis::UnlistedSite,
            unit: cellgov_event::UnitId::new(1),
            pc: 0x8000_0000_0000_ce3c,
            lr: 0x8000_0000_0000_c85c,
            registered: 0,
        }],
        console: Vec::new(),
        thread0: None,
        thread1: None,
        hypercall_sites: Default::default(),
        progress: Default::default(),
    }
}

#[test]
fn a_boot_cut_off_by_its_step_cap_yields_no_rows() {
    assert!(matches!(
        census_rows(PUP_355, 100, &boot_stopped_by(KernelRunStop::StepCap)),
        Err(RepositoryCensusError::StepCap {
            max_steps: 100,
            steps: 100,
            reads: 1,
            ref threads,
        }) if threads.iter().all(Option::is_none)
    ));
}

#[test]
fn a_boot_stopped_by_a_refused_read_keeps_that_read_as_refused() {
    let stop = KernelRunStop::Refused(HypercallRefusal::RepositoryNode {
        key: bi_rgntotal(),
        unit: cellgov_event::UnitId::new(1),
        pc: 0x8000_0000_0000_ce3c,
    });
    let rows =
        census_rows(PUP_355, 100, &boot_stopped_by(stop)).expect("a refusal is a census end");
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].pup_sha256, PUP_355);
    assert_eq!(rows[0].key, bi_rgntotal());
    assert!(!rows[0].answered(), "the refused read is logged as refused");
}

#[test]
fn a_refused_repository_read_names_its_key_as_text() {
    let key = cellgov_ps3_abi::lv1::repository::RepositoryKey {
        lpar: 2,
        n1: 0x6269_0000,
        n2: 0x7267_6e74_6f74_616c,
        n3: 0,
        n4: 0,
    };
    let stop = KernelRunStop::Refused(HypercallRefusal::RepositoryNode {
        key,
        unit: cellgov_event::UnitId::new(1),
        pc: 0x8000_0000_0000_ce3c,
    });
    assert_eq!(
        stop_text(&stop),
        "a refused repository read of lpar 2 bi.rgntotal at pc 0x800000000000ce3c"
    );
}
