//! Deterministic seeded RNG: SplitMix64.
//!
//! Integer-only, platform-independent, and fully determined by the seed
//! plus the number of draws consumed. The complete generator state is
//! the single `u64` returned by `state()` / restored by `from_state`;
//! snapshots store it verbatim so replays resume the exact stream.
//!
//! Test vectors below were derived with an independent Python
//! implementation of the SplitMix64 reference algorithm (see
//! `VERIFICATION.md`), not by running this code.

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rng {
    state: u64,
}

impl Rng {
    pub const fn new(seed: u64) -> Self {
        Self { state: seed }
    }

    pub const fn from_state(state: u64) -> Self {
        Self { state }
    }

    pub const fn state(&self) -> u64 {
        self.state
    }

    pub fn next_u64(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// Uniform `f32` in `[0.0, 1.0)` using the top 24 bits (exactly
    /// representable in `f32`), so results are identical everywhere.
    pub fn next_f32_unit(&mut self) -> f32 {
        ((self.next_u64() >> 40) as f32) / (1u64 << 24) as f32
    }

    /// Uniform `f32` in `[min, max)`. Returns `min` if `max <= min`.
    pub fn range_f32(&mut self, min: f32, max: f32) -> f32 {
        if !(max > min) {
            return min;
        }
        min + (max - min) * self.next_f32_unit()
    }

    /// Uniform integer in `[min, max]` (inclusive). `min` if `max <= min`.
    /// Modulo reduction is acceptable here: determinism matters, not
    /// cryptographic uniformity, and the bias is documented.
    pub fn range_u64(&mut self, min: u64, max: u64) -> u64 {
        if max <= min {
            return min;
        }
        let span = max - min + 1;
        min + self.next_u64() % span
    }

    pub fn next_bool(&mut self) -> bool {
        self.next_u64() & 1 == 1
    }
}

impl Default for Rng {
    fn default() -> Self {
        Self::new(0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splitmix64_known_vectors_seed0() {
        // Independently derived (Python) SplitMix64 reference outputs.
        let mut rng = Rng::new(0);
        assert_eq!(rng.next_u64(), 0xe220_a839_7b1d_cdaf);
        assert_eq!(rng.next_u64(), 0x6e78_9e6a_a1b9_65f4);
        assert_eq!(rng.next_u64(), 0x06c4_5d18_8009_454f);
        assert_eq!(rng.next_u64(), 0xf88b_b8a8_724c_81ec);
    }

    #[test]
    fn splitmix64_known_vectors_seed42() {
        let mut rng = Rng::new(42);
        assert_eq!(rng.next_u64(), 0xbdd7_3226_2feb_6e95);
        assert_eq!(rng.next_u64(), 0x28ef_e333_b266_f103);
    }

    #[test]
    fn deterministic_same_seed_same_stream() {
        let mut a = Rng::new(12345);
        let mut b = Rng::new(12345);
        for _ in 0..1000 {
            assert_eq!(a.next_u64(), b.next_u64());
        }
        assert_eq!(a.state(), b.state());
    }

    #[test]
    fn different_seeds_diverge() {
        let mut a = Rng::new(1);
        let mut b = Rng::new(2);
        let va: Vec<u64> = (0..8).map(|_| a.next_u64()).collect();
        let vb: Vec<u64> = (0..8).map(|_| b.next_u64()).collect();
        assert_ne!(va, vb);
    }

    #[test]
    fn state_restore_resumes_stream() {
        let mut a = Rng::new(99);
        a.next_u64();
        a.next_u64();
        let saved = a.state();
        let expected: Vec<u64> = (0..4).map(|_| a.next_u64()).collect();
        let mut restored = Rng::from_state(saved);
        let replayed: Vec<u64> = (0..4).map(|_| restored.next_u64()).collect();
        assert_eq!(expected, replayed);
    }

    #[test]
    fn ranges_are_respected() {
        let mut rng = Rng::new(7);
        for _ in 0..10_000 {
            let v = rng.range_f32(-2.5, 3.5);
            assert!(v >= -2.5 && v < 3.5, "out of range: {v}");
            let u = rng.range_u64(5, 9);
            assert!((5..=9).contains(&u));
        }
        assert_eq!(rng.range_f32(1.0, 1.0), 1.0);
        assert_eq!(rng.range_u64(4, 4), 4);
        assert_eq!(rng.range_u64(9, 5), 9);
    }

    #[test]
    fn unit_f32_exact_and_bounded() {
        let mut rng = Rng::new(3);
        for _ in 0..10_000 {
            let v = rng.next_f32_unit();
            assert!(v >= 0.0 && v < 1.0);
        }
    }
}
