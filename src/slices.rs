/// The `len` bytes of `bytes` from `start` on, `None` when they end past it. For lengths read from a file: the end is
/// never computed, since `start + len` wraps on 32-bit targets.
pub(crate) fn part(bytes: &[u8], start: usize, len: usize) -> Option<&[u8]> {
    bytes.get(start..)?.get(..len)
}

#[cfg(test)]
mod tests {
    use super::part;

    #[test]
    fn a_part_past_the_end_is_none_whatever_its_length() {
        assert_eq!(part(b"abcd", 1, 2), Some(&b"bc"[..]));
        assert_eq!(part(b"abcd", 4, 0), Some(&b""[..]));
        assert_eq!(part(b"abcd", 1, 4), None);
        assert_eq!(part(b"abcd", 5, 0), None);
        assert_eq!(part(b"abcd", 3, usize::MAX - 1), None);
    }
}
