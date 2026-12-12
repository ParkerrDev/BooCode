//! A stable 64 bit FNV-1a hash for cache keys.
//!
//! The key only has to change when the command changes and stay the same
//! across Rust releases, so a tiny fixed hash beats `DefaultHasher` (whose
//! algorithm is not promised to stay put) and an extra dependency.

const OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
const PRIME: u64 = 0x0000_0100_0000_01b3;

/// Incremental FNV-1a over length-prefixed fields.
#[derive(Debug, Clone, Copy)]
pub struct Fnv(u64);

impl Default for Fnv {
    fn default() -> Self {
        Self(OFFSET)
    }
}

impl Fnv {
    fn bytes(&mut self, data: &[u8]) {
        for byte in data {
            self.0 ^= u64::from(*byte);
            self.0 = self.0.wrapping_mul(PRIME);
        }
    }

    /// Adds one field. The length prefix keeps `["ab", "c"]` and `["a", "bc"]` apart.
    pub fn field(&mut self, data: &[u8]) {
        let len = u64::try_from(data.len()).unwrap_or(u64::MAX);
        self.bytes(&len.to_le_bytes());
        self.bytes(data);
    }

    /// The hash so far.
    #[must_use]
    pub fn finish(self) -> u64 {
        self.0
    }
}

#[cfg(test)]
mod tests {
    use super::Fnv;

    #[test]
    fn fields_are_separated() {
        let mut one = Fnv::default();
        one.field(b"ab");
        one.field(b"c");
        let mut two = Fnv::default();
        two.field(b"a");
        two.field(b"bc");
        assert_ne!(one.finish(), two.finish());
    }

    #[test]
    fn matches_the_published_fnv1a_vectors() {
        let mut empty = Fnv::default();
        empty.bytes(b"");
        assert_eq!(empty.finish(), 0xcbf2_9ce4_8422_2325);
        let mut a = Fnv::default();
        a.bytes(b"a");
        assert_eq!(a.finish(), 0xaf63_dc4c_8601_ec8c);
    }
}
