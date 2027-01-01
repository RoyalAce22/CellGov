//! Small read-only diagnostic helpers. The fault, exit and max-step
//! formatters in sibling submodules and the boot step loop share them.

use cellgov_mem::GuestMemory;

use cellgov_log::guest_bytes;

pub(crate) fn ascii_safe_preview(bytes: &[u8]) -> String {
    bytes
        .iter()
        .map(|&b| {
            if (0x20..=0x7E).contains(&b) {
                b as char
            } else {
                '.'
            }
        })
        .collect()
}

/// `mem` must be the space the PC executed in.
pub(crate) fn fetch_raw_at(mem: &GuestMemory, pc: u64) -> Option<u32> {
    let range = cellgov_mem::ByteRange::new(cellgov_mem::GuestAddr::new(pc), 4)?;
    let b = mem.read(range)?;
    Some(u32::from_be_bytes([b[0], b[1], b[2], b[3]]))
}

/// The instruction word `raw` as `0x%08x`, marked as guest memory.
pub(crate) fn raw_word_text(raw: u32) -> String {
    guest_bytes(4, &format!("0x{raw:08x}"))
}

/// `bytes` as two-digit hexadecimal numbers with a space between them.
pub(crate) fn hex_row(bytes: &[u8]) -> String {
    let numbers: Vec<String> = bytes.iter().map(|b| format!("{b:02x}")).collect();
    numbers.join(" ")
}

/// The [`raw_word_text`] of the instruction at `pc`, and its mnemonic.
///
/// A word that does not decode has the mnemonic `<baddec>`. An
/// unmapped `pc` gives `<unmapped>` for both. `mem` must be the space
/// the PC executed in.
pub(crate) fn raw_and_mnemonic(mem: &GuestMemory, pc: u64) -> (String, String) {
    match fetch_raw_at(mem, pc) {
        Some(w) => (
            raw_word_text(w),
            cellgov_ppu::decode::decode(w)
                .ok()
                .map(|insn| <&'static str>::from(&insn).to_string())
                .unwrap_or_else(|| "<baddec>".into()),
        ),
        None => ("<unmapped>".to_string(), "<unmapped>".to_string()),
    }
}

/// Empty for the boot space, so a single-process report is unchanged.
pub(crate) fn space_tag(space: cellgov_core::AddressSpaceId) -> String {
    if space == cellgov_core::AddressSpaceId::BOOT {
        String::new()
    } else {
        format!("  space={}", space.raw())
    }
}

/// The entries of `counts`, highest count first and lowest key on a
/// tie.
pub(crate) fn ranked<K: Ord, V: Ord>(counts: &std::collections::BTreeMap<K, V>) -> Vec<(&K, &V)> {
    let mut sorted: Vec<_> = counts.iter().collect();
    sorted.sort_by(|&(key_a, c_a), &(key_b, c_b)| c_b.cmp(c_a).then(key_a.cmp(key_b)));
    sorted
}

/// The label of the region that holds `[addr, addr+len)`, or `<unmapped>`.
///
/// `len` must match the caller's read width. With `len=1`, a PC 1-3
/// bytes before a boundary reads as mapped when a 4-byte fetch fails.
/// A range across regions that sit end to end names every region it
/// reaches, joined with `+`.
pub(crate) fn region_label_at(mem: &GuestMemory, addr: u64, len: u64) -> String {
    if !mem.holds(addr, len) {
        return String::from("<unmapped>");
    }
    let end = addr.saturating_add(len);
    let labels: Vec<&str> = mem
        .regions()
        .filter(|r| r.base() < end && addr < r.base().saturating_add(r.size()))
        .map(|r| r.label())
        .collect();
    labels.join("+")
}

/// Longest readable prefix of `[buf, buf+len)` via O(log len) probes.
pub(crate) fn longest_readable_prefix(
    mem: &cellgov_mem::GuestMemory,
    buf: u64,
    len: u64,
) -> Option<(u64, Vec<u8>)> {
    if len == 0 {
        return None;
    }
    let mut lo = 0u64;
    let mut hi = len;
    while lo < hi {
        let mid = lo + (hi - lo).div_ceil(2);
        let hit = cellgov_mem::ByteRange::new(cellgov_mem::GuestAddr::new(buf), mid)
            .and_then(|r| mem.read(r))
            .is_some();
        if hit {
            lo = mid;
        } else {
            hi = mid - 1;
        }
    }
    if lo == 0 {
        return None;
    }
    let r = cellgov_mem::ByteRange::new(cellgov_mem::GuestAddr::new(buf), lo)?;
    let bytes = mem.read(r)?.to_vec();
    Some((lo, bytes))
}

pub(crate) fn format_hle_idx(idx: u32) -> String {
    format!("<hle-idx-{idx}>")
}

/// Whether the step that produced `result` yielded a hypercall.
///
/// The `sc` of a hypercall has LEV = 1, and its r11 holds an LV1
/// hypercall number.
///
/// [PPC-Book3 p:65 s:5.5] A System Call interrupt sets MSR\[HV\] when LEV = 1.
pub(crate) fn is_hypercall(result: &cellgov_exec::ExecutionStepResult) -> bool {
    result.local_diagnostics.syscall_lev == Some(1)
}

#[cfg(test)]
#[path = "tests/helpers_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "tests/region_label_seam_tests.rs"]
mod region_label_seam_tests;
