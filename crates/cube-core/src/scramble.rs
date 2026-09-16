use crate::movegen::{moves, MOVE_COUNT};
use crate::moves::make_move;
use crate::state::CubeState;

/// Small deterministic PRNG (PCG-XSH-RR 64/32).
///
/// Hand-rolled rather than pulled from `rand` so that a given seed produces the
/// same scramble natively and in WebAssembly — benchmark seeds are quoted in
/// failure reports and have to replay exactly.
#[derive(Clone)]
pub struct Rng {
    state: u64,
    inc: u64,
}

impl Rng {
    pub fn new(seed: u64) -> Self {
        let mut rng = Rng {
            state: 0,
            inc: (seed << 1) | 1,
        };
        rng.next_u32();
        rng.state = rng.state.wrapping_add(seed);
        rng.next_u32();
        rng
    }

    pub fn next_u32(&mut self) -> u32 {
        let old = self.state;
        self.state = old
            .wrapping_mul(6364136223846793005)
            .wrapping_add(self.inc);
        let xorshifted = (((old >> 18) ^ old) >> 27) as u32;
        let rot = (old >> 59) as u32;
        xorshifted.rotate_right(rot)
    }

    /// Uniform in `[0, bound)`, debiased by rejection.
    pub fn below(&mut self, bound: u32) -> u32 {
        assert!(bound > 0);
        let threshold = bound.wrapping_neg() % bound;
        loop {
            let r = self.next_u32();
            if r >= threshold {
                return r % bound;
            }
        }
    }

    /// Uniform in `[min, max)`.
    pub fn range(&mut self, min: u32, max: u32) -> u32 {
        if max <= min {
            return min;
        }
        min + self.below(max - min)
    }
}

#[derive(Clone, Copy, Debug)]
pub struct ScrambleSettings {
    pub seed: u64,
    pub move_count_min: u32,
    pub move_count_max: u32,
}

impl ScrambleSettings {
    /// What `SolverController.testRunScrambleSettings` uses for benchmarking.
    pub fn benchmark(seed: u64) -> Self {
        ScrambleSettings {
            seed,
            move_count_min: 100,
            move_count_max: 150,
        }
    }

    /// A shorter scramble, for watching a solve.
    pub fn demo(seed: u64) -> Self {
        ScrambleSettings {
            seed,
            move_count_min: 20,
            move_count_max: 30,
        }
    }
}

/// Generate a random scramble, returning both the move sequence and the state.
///
/// Uses the same two redundancy rules as the searches, so the sequence never
/// contains a move that is trivially cancellable by its predecessor.
pub fn scramble(settings: ScrambleSettings) -> (Vec<u8>, CubeState) {
    let mut rng = Rng::new(settings.seed);
    let target = rng.range(settings.move_count_min, settings.move_count_max);

    let mut state = CubeState::SOLVED;
    let mut sequence = Vec::with_capacity(target as usize);
    let mut prev: Option<u8> = None;

    while (sequence.len() as u32) < target {
        let index = rng.below(MOVE_COUNT as u32) as u8;
        let mv = &moves()[index as usize];

        if let Some(prev_index) = prev {
            let prev_mv = &moves()[prev_index as usize];
            if mv.face == prev_mv.face {
                continue;
            }
            if mv.face == prev_mv.opposite_face && mv.face > prev_mv.face {
                continue;
            }
        }

        state = make_move(mv, state);
        sequence.push(index);
        prev = Some(index);
    }

    (sequence, state)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scramble_is_deterministic() {
        let a = scramble(ScrambleSettings::benchmark(42));
        let b = scramble(ScrambleSettings::benchmark(42));
        assert_eq!(a.0, b.0);
        assert_eq!(a.1, b.1);

        let c = scramble(ScrambleSettings::benchmark(43));
        assert_ne!(a.0, c.0);
    }

    #[test]
    fn scramble_respects_move_count_and_redundancy_rules() {
        for seed in 0..50 {
            let settings = ScrambleSettings::benchmark(seed);
            let (sequence, _) = scramble(settings);
            assert!((sequence.len() as u32) >= settings.move_count_min);
            assert!((sequence.len() as u32) < settings.move_count_max);

            for pair in sequence.windows(2) {
                let a = &moves()[pair[0] as usize];
                let b = &moves()[pair[1] as usize];
                assert_ne!(a.face, b.face, "same face turned twice in a row");
                assert!(
                    !(b.face == a.opposite_face && b.face > a.face),
                    "non-canonical opposite-face ordering"
                );
            }
        }
    }

    #[test]
    fn scramble_inverse_solves() {
        for seed in 0..50 {
            let (sequence, mut state) = scramble(ScrambleSettings::benchmark(seed));
            assert!(!state.is_solved());
            for &index in sequence.iter().rev() {
                let inverse = moves()[index as usize].inverse_index();
                state = make_move(&moves()[inverse as usize], state);
            }
            assert!(state.is_solved(), "seed {seed}");
        }
    }

    #[test]
    fn rng_below_is_roughly_uniform() {
        let mut rng = Rng::new(7);
        let mut buckets = [0u32; MOVE_COUNT];
        let n = 180_000;
        for _ in 0..n {
            buckets[rng.below(MOVE_COUNT as u32) as usize] += 1;
        }
        let expected = n / MOVE_COUNT as u32;
        for (i, count) in buckets.iter().enumerate() {
            let deviation = (*count as i64 - expected as i64).abs();
            assert!(
                deviation < expected as i64 / 10,
                "bucket {i}: {count} vs expected ~{expected}"
            );
        }
    }
}
