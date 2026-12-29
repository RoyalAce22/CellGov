//! A view of a structure that shows each byte that is not 0.

/// The offset and the value of each big-endian word of `bytes` that is not 0.
pub fn words(bytes: &[u8]) -> Vec<(usize, u32)> {
    (bytes.chunks(4).enumerate())
        .map(|(index, word)| (4 * index, u32::from_be_bytes(word.try_into().unwrap())))
        .filter(|&(_, word)| word != 0)
        .collect()
}
