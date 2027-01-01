use super::*;

#[test]
fn a_process_exit_names_the_code_and_the_calls() {
    let exit = ProcessExitInfo {
        code: 0x8001_0005,
        call_pc: 0x100,
    };
    let mut calls = SyscallRing::new();
    calls.push((22, 0x100));
    assert_eq!(
        format_process_exit(&exit, None, 6578, &PcRing::new(), &calls),
        "PROCESS_EXIT(code=CELL_ESRCH (0x80010005)) at step 6578 (PC=0x00000100)\n  \
         last 1 syscalls:\n    LV2 sys_process_exit (22) at 0x00000100"
    );
}

#[test]
fn a_pending_return_code_shows_its_name() {
    let rows = [
        (0xFFFF_FFFF_8001_000B, "CELL_ETIMEDOUT (0x8001000b)"),
        // Not a sign-extended code.
        (0x8001_000B, "2147549195"),
    ];
    for (code, shown) in rows {
        assert_eq!(
            pending_text(&PendingResponse::ReturnCode { code }),
            format!("ReturnCode {{ code: {shown} }}")
        );
    }
}
