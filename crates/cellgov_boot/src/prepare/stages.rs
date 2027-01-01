//! The boot's stage sequence.

use std::time::Instant;

use cellgov_diag::Place;

use super::types::{BootDebugOptions, PrepareOptions, PreparedBoot, StartupTimings};
use super::{entry, finish, firmware, host, image, loaders, module_start, params, providers};
use crate::prx::{install_kernel_context_opd, pre_init_tls};
use crate::stage::{enter_stage, Stage};
use crate::{now, BootError};

/// Bring a title from decrypted ELF bytes to a runtime whose primary
/// unit is one `step()` from its first instruction.
///
/// Each stage reads state that the stages above it produced. These
/// orderings are fixed:
/// - the runtime and LV2 host exist before any `module_start`;
/// - the primary unit registers before any `module_start`, so the
///   transient units have a `PpuThreadId` to alias;
/// - the debug patches land after every `module_start`.
///
/// # Errors
///
/// Any stage's refusal, as the [`BootError`] variant naming it. Nothing
/// here ends the process; a refusal drops the partly-built runtime.
pub fn prepare(opts: PrepareOptions<'_>) -> Result<PreparedBoot, BootError> {
    let PrepareOptions {
        mut title,
        execution,
        diagnostics,
        services,
    } = opts;
    let t_start = Instant::now();
    let elf_data = std::mem::take(&mut title.elf_data);
    let sink = services.sink.as_ref();

    // 1. Guest address space, with the title image loaded into it.
    enter_stage(sink, Place::START, Stage::Image);
    let mut image = image::load_image(&title, &execution, &diagnostics, sink, &elf_data, t_start)?;

    // 2. The firmware PRX set the title's import tables name.
    enter_stage(sink, Place::START, Stage::FirmwareModules);
    let firmware::FirmwareSet {
        prx_modules,
        verified,
        host_link,
        t_hle_bind,
        t_prx_load,
    } = firmware::load_firmware_set(
        &title,
        &diagnostics,
        &services,
        &elf_data,
        &mut image.mem,
        image.code_floor,
        t_start,
    )?;

    // 3. The TLS area and the guest heap floor, above everything now
    // resident.
    let placement = firmware::place_guest_heap(&elf_data, &prx_modules, image.code_floor, sink)?;
    pre_init_tls(&elf_data, &mut image.mem, placement.tls, Place::START, sink)?;
    // The kernel-context OPD lives in the TLS area. Every PRX's
    // module_start entry reads it through r11/r12, so it goes in once
    // before the module_start loop.
    install_kernel_context_opd(&mut image.mem, placement.tls)?;
    // Every code span the boot loads is now resident and declared; the
    // writes below (the argument block, debug patches) land above the
    // floor, and a read-only page refuses them.
    image::fence_title_memory(&mut image.mem);

    // 4. Process parameters: step budget, priority, stack, TLS.
    let params = params::resolve_boot_params(&execution, sink, &elf_data)?;

    // 5. What the boot loaded.
    if diagnostics.print_banner {
        host::report_boot_banner(&title, &execution, sink, &image, &params, &prx_modules);
    }

    // 6. Runtime and LV2 host.
    let (mut rt, authid_source) = host::build_runtime(
        image.mem,
        &title,
        sink,
        &params,
        placement.alloc_base,
        verified.as_ref(),
        host_link,
    );
    rt.set_trivial_commit_fast_path(execution.engine.trivial_commit_fast_path);
    if let Some(tap) = services.taps.runtime() {
        rt.set_tap(tap);
    }
    host::register_prx_modules(&mut rt, &prx_modules)?;

    // 7. Execution-unit factories, inherited by guest-created threads.
    let debug_opts = BootDebugOptions {
        dump_at_pc: diagnostics.dump_at_pc,
        dump_skip: diagnostics.dump_skip,
        profile_pairs: diagnostics.profile_pairs,
        ppu_tap: services.taps.ppu(),
    };
    let thread_shadow = loaders::ThreadShadow::default();
    loaders::install_unit_factories(&mut rt, debug_opts.clone(), thread_shadow.clone());

    // 8. Spawned-child image loader.
    let child_init = loaders::install_spawn_loader(
        &mut rt,
        &title,
        &services,
        diagnostics.profile_pairs,
        thread_shadow.clone(),
    );

    // 9. Guest-visible content, mounts last.
    providers::register_sibling_images(&mut rt, title.elf_path)?;
    providers::register_content(&mut rt, &title, &diagnostics, sink)?;
    providers::register_mounts(&mut rt, &title, &diagnostics, sink)?;

    // 10. The title's primary entry state.
    let mut state = image.state;
    entry::seed_primary_entry_state(
        &mut rt,
        &mut state,
        &execution,
        &diagnostics,
        sink,
        &params,
        entry::ProcessStart {
            entry: image.entry,
            tls: placement.tls,
        },
    )?;

    // 11. Predecode shadow over the entry state's executable code,
    // with the passes the engine options name. Each thread that the boot
    // process creates before its first process spawn shares it.
    let shadow = entry::build_instruction_shadow(
        &rt,
        &elf_data,
        &placement,
        image.code_floor,
        execution.engine.ppu_shadow,
        sink,
    )?;
    thread_shadow.offer(shadow.as_ref());
    let entry_r1 = state.gpr[1];
    let entry_pc = state.pc;

    // 12. The primary unit, held non-runnable until module_start ends.
    let primary_unit_id =
        entry::register_primary_unit(&mut rt, state, shadow, debug_opts, &params, image.entry)?;

    // 13. Every loaded PRX's module_start.
    enter_stage(sink, now(&rt), Stage::ModuleStart(None));
    let counts = module_start::run_module_starts(
        &mut rt,
        &prx_modules,
        title.identity.overrides,
        &diagnostics,
        &services,
        module_start::PrimaryThread {
            unit: primary_unit_id,
            tls: placement.tls,
            entry_r1,
        },
    )?;

    // 14. Debug patches and dumps.
    finish::apply_patch_bytes(&mut rt, &execution, &diagnostics, sink)?;
    finish::dump_boot_memory(&rt, diagnostics.dump_mem_boot_addrs, sink);

    // 15. Invariants, then release the primary to the step loop.
    finish::assert_gating_state_coherent_with_host(&rt, !prx_modules.is_empty());
    finish::assert_module_start_completeness(&counts);
    rt.clear_unit_status_override(primary_unit_id);

    // 16. The RSX settings the manifest opts into, before the first step.
    finish::apply_rsx_settings(&mut rt, title.manifest, execution.strict_reserved);
    enter_stage(sink, now(&rt), Stage::Title(entry_pc));

    Ok(PreparedBoot {
        rt,
        elf_data,
        child_init,
        timings: StartupTimings {
            mem_alloc: image.t_mem_alloc,
            elf_load: image.t_elf_load - image.t_mem_alloc,
            hle_bind: t_hle_bind - image.t_elf_load,
            prx_load: t_prx_load - t_hle_bind,
        },
        step_budget: params.step_budget,
        authid_source,
    })
}
