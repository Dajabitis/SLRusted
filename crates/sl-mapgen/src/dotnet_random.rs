//! Bit-exact port of seeded `System.Random` from the mscorlib shipped with the game.
//!
//! The client generates the facility itself from the seed it receives, so every value drawn
//! here has to match the original generator exactly, including the order of calls.

const MBIG: i32 = i32::MAX;
const MSEED: i32 = 161_803_398;
/// `1.0 / int.MaxValue` as emitted by the C# compiler.
const SAMPLE_SCALE: f64 = 4.656612875245797E-10;

/// Knuth's subtractive generator, as implemented by `System.Random(int Seed)`.
#[derive(Clone, Debug)]
pub struct DotNetRandom {
    inext: usize,
    inextp: usize,
    seed_array: [i32; 56],
}

impl DotNetRandom {
    pub fn new(seed: i32) -> Self {
        let mut seed_array = [0i32; 56];
        let subtraction = if seed == i32::MIN { MBIG } else { seed.abs() };
        let mut mj = MSEED - subtraction;
        seed_array[55] = mj;
        let mut mk = 1;
        let mut ii = 0;
        for _ in 1..55 {
            ii += 21;
            if ii >= 55 {
                ii -= 55;
            }
            seed_array[ii] = mk;
            mk = mj - mk;
            if mk < 0 {
                mk += MBIG;
            }
            mj = seed_array[ii];
        }
        for _ in 1..5 {
            for k in 1..56 {
                let mut n = k + 30;
                if n >= 55 {
                    n -= 55;
                }
                seed_array[k] = seed_array[k].wrapping_sub(seed_array[1 + n]);
                if seed_array[k] < 0 {
                    seed_array[k] += MBIG;
                }
            }
        }
        Self {
            inext: 0,
            inextp: 21,
            seed_array,
        }
    }

    fn internal_sample(&mut self) -> i32 {
        let mut inext = self.inext + 1;
        if inext >= 56 {
            inext = 1;
        }
        let mut inextp = self.inextp + 1;
        if inextp >= 56 {
            inextp = 1;
        }
        let mut num = self.seed_array[inext].wrapping_sub(self.seed_array[inextp]);
        if num == MBIG {
            num -= 1;
        }
        if num < 0 {
            num += MBIG;
        }
        self.seed_array[inext] = num;
        self.inext = inext;
        self.inextp = inextp;
        num
    }

    fn sample(&mut self) -> f64 {
        self.internal_sample() as f64 * SAMPLE_SCALE
    }

    fn sample_for_large_range(&mut self) -> f64 {
        let mut result = self.internal_sample();
        if self.internal_sample() % 2 == 0 {
            result = -result;
        }
        (result as f64 + 2147483646.0) / 4294967293.0
    }

    /// `Next()`: a value in `[0, int.MaxValue)`.
    pub fn next_int(&mut self) -> i32 {
        self.internal_sample()
    }

    /// `Next(maxValue)`: a value in `[0, max_value)`. Panics on negative `max_value`, like .NET throws.
    pub fn next_max(&mut self, max_value: i32) -> i32 {
        assert!(
            max_value >= 0,
            "max_value must be non-negative, got {max_value}"
        );
        (self.sample() * max_value as f64) as i32
    }

    /// `Next(minValue, maxValue)`: a value in `[min_value, max_value)`.
    pub fn next_range(&mut self, min_value: i32, max_value: i32) -> i32 {
        assert!(
            min_value <= max_value,
            "min_value {min_value} > max_value {max_value}"
        );
        let range = max_value as i64 - min_value as i64;
        if range <= MBIG as i64 {
            (self.sample() * range as f64) as i32 + min_value
        } else {
            ((self.sample_for_large_range() * range as f64) as i64 + min_value as i64) as i32
        }
    }

    /// `NextDouble()`: a value in `[0.0, 1.0)`.
    pub fn next_double(&mut self) -> f64 {
        self.sample()
    }

    /// `NextBytes(byte[])`.
    pub fn next_bytes(&mut self, buffer: &mut [u8]) {
        for b in buffer {
            *b = self.internal_sample() as u8;
        }
    }
}
