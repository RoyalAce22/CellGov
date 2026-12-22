//! The capture `lv1_allocated_page_translation` holds the code and the
//! dispatch words of `write_htab_entry` for a page of an allocated region
//! that the reference console's lv1 runs.

const PROBE: &str = "lv1_allocated_page_translation";

const ALLOCATED_REGION_TOPIC: &str = "topic:lv1.memory.allocated_memory_region";

/// The rows of the capture file `file`, after its header `header`, split
/// at tabs.
fn rows(file: &str, header: &str) -> Vec<Vec<String>> {
    let path = cellgov_micro_suite::required_peek!(PROBE, file);
    let name = path.display().to_string();
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{name}: {e}"));
    let mut lines = text.lines();
    assert_eq!(lines.next(), Some(header), "{name}: header");
    lines
        .map(|line| line.split('\t').map(str::to_string).collect())
        .collect()
}

fn hex(cell: &str) -> u64 {
    u64::from_str_radix(cell.trim_start_matches("0x"), 16).unwrap_or_else(|e| panic!("{cell}: {e}"))
}

/// The address and the value of the word `role` in `words.tsv`. Both reads
/// of the word must agree.
fn word(role: &str) -> (u64, u64) {
    let rows = rows("words.tsv", "address\trole\treads\tagree\tvalue");
    let row = rows
        .iter()
        .find(|row| row.get(1).map(String::as_str) == Some(role))
        .unwrap_or_else(|| panic!("no row for {role}"));
    assert_eq!(row.len(), 5, "{role}: columns");
    assert_eq!((row[2].as_str(), row[3].as_str()), ("2", "yes"), "{role}");
    (hex(&row[0]), hex(&row[4]))
}

/// The code ranges of `code.tsv`: first byte, last byte, what they hold.
/// Each row's words must agree between the two reads and equal the
/// shipped image.
fn stock_ranges() -> Vec<(u64, u64, String)> {
    let rows = rows("code.tsv", "first\tlast\tholds\tdoublewords\tagree\tstock");
    rows.into_iter()
        .map(|row| {
            assert_eq!(row.len(), 6, "{row:?}");
            let (first, last) = (hex(&row[0]), hex(&row[1]));
            assert_eq!(
                row[3].parse::<u64>().ok(),
                Some((last + 1 - first) / 8),
                "{row:?}"
            );
            assert_eq!(
                (row[4].as_str(), row[5].as_str()),
                ("yes", "identical"),
                "{row:?}"
            );
            (first, last, row[2].clone())
        })
        .collect()
}

/// Returns the first and last instruction addresses of each archived citation
/// for the allocated region. A single-address citation uses the same address
/// for both bounds.
fn allocated_region_cites() -> Vec<(u64, u64)> {
    let tags = include_str!("../../../../../docs/reference/facts/tables/fact_tag.tsv");
    let citations = include_str!("../../../../../docs/reference/facts/tables/fact_citation.tsv");
    let fact_ids: Vec<_> = tags
        .lines()
        .filter_map(|row| row.split_once('\t'))
        .filter(|&(_, tag)| tag == ALLOCATED_REGION_TOPIC)
        .map(|(fact_id, _)| fact_id)
        .collect();
    let parse = |text: &str| -> (u64, usize) {
        let digits = text
            .chars()
            .take_while(char::is_ascii_hexdigit)
            .collect::<String>();
        (hex(&digits), digits.len())
    };
    // Split the prefix so the citation guard does not interpret it as a firmware citation.
    citations
        .lines()
        .filter_map(|row| row.split_once('\t'))
        .filter(|(fact_id, _)| fact_ids.contains(fact_id))
        .filter_map(|(_, citation)| citation.strip_prefix(concat!("[OFW", "-4.93 lv1 a:0x")))
        .map(|cite| {
            let (first, len) = parse(cite);
            let (last, tail) = match cite[len..].strip_prefix("-0x") {
                Some(rest) => {
                    let (last, len) = parse(rest);
                    (last, &rest[len..])
                }
                None => (first, &cite[len..]),
            };
            assert!(
                tail == "]",
                "{first:#x}: a citation that does not close after its address"
            );
            (first, last)
        })
        .collect()
}

#[test]
fn the_console_lv1_dispatches_an_allocated_page_to_the_cited_method() {
    // The class entry at +24 links the TOC slot to the translate method's descriptor.
    // The capture holds the descriptor and method code.
    let cites = allocated_region_cites();
    let (slot, class) = word("toc_slot_allocated_region_class");
    let (entry, descriptor) = word("allocated_region_class_entry_24");
    let (descriptor_at, method) = word("translate_method_descriptor");
    for address in [slot, entry, descriptor_at] {
        assert!(cites.contains(&(address, address)), "{address:#x} uncited");
    }
    assert_eq!(entry, class + 24);
    assert_eq!(descriptor_at, descriptor);
    let ranges = stock_ranges();
    let method_range = ranges
        .iter()
        .find(|(_, _, holds)| holds == "allocated_translate_method")
        .expect("the method's range");
    assert_eq!(method_range.0, method);
}

#[test]
fn the_console_lv1_runs_the_shipped_code_of_each_cite_of_the_allocated_page_r3() {
    // This fixed list detects a missing archive citation even if the archive
    // no longer returns its range.
    let required_code = [
        (0x2C_14F8, 0x2C_1508),
        (0x2C_F4C8, 0x2C_F4C8),
        (0x2C_F4F8, 0x2C_F4F8),
        (0x2D_DE54, 0x2D_DE80),
        (0x2D_DFC0, 0x2D_E000),
        (0x2D_E008, 0x2D_E01C),
        (0x2D_E020, 0x2D_E050),
        (0x2D_E080, 0x2D_E080),
        (0x2D_EAC4, 0x2D_EACC),
        (0x2D_EAE0, 0x2D_EAE8),
        (0x2D_F05C, 0x2D_F0D4),
        (0x2D_F0FC, 0x2D_F12C),
        (0x2D_F244, 0x2D_F244),
        (0x2E_D5C4, 0x2E_D5DC),
        (0x2E_D60C, 0x2E_D618),
    ];
    let cites = allocated_region_cites();
    let ranges = stock_ranges();
    for (first, last) in required_code {
        assert!(
            cites.contains(&(first, last)),
            "{first:#x}-{last:#x}: missing allocated region code citation"
        );
        assert!(
            ranges
                .iter()
                .any(|&(lo, hi, _)| lo <= first && last + 3 <= hi),
            "{first:#x}-{last:#x}: no stock range of the capture holds it"
        );
    }
}
