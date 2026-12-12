// SPDX-License-Identifier: AGPL-3.0-only
//! Rows of a tile, as bits.

/// The bits of rows `from..from + count` of a tile, the first row lowest.
pub(super) fn rows(from: u32, count: u32) -> u32 {
    let upto = |n: u32| if n >= 32 { u32::MAX } else { (1 << n) - 1 };
    upto(from + count) & !upto(from)
}

#[cfg(test)]
mod tests {
    use super::rows;

    #[test]
    fn rows_are_bits_from_the_top() {
        assert_eq!(rows(0, 32), u32::MAX);
        assert_eq!(rows(0, 16), 0xffff);
        assert_eq!(rows(16, 16), 0xffff_0000);
        assert_eq!(rows(4, 0), 0);
    }
}
