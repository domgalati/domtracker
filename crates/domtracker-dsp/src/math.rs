//! Quick stand-ins for library maths that runs on every sample. Each is as close to the library's as
//! an f32 sample can show, or says how far off it is, and the tests hold them to that.

/// sin(2π·t) for t in turns, without the library call. Folds t into a quarter turn and uses the
/// Taylor series to x^11, which is within 6e-8 of `f64::sin` there: far below what an f32
/// sample can hold, and several times quicker on the handheld's ARM cores.
#[inline]
pub fn sin_turns(t: f64) -> f64 {
    let mut r = t - t.round(); // -0.5..=0.5
    if r > 0.25 {
        r = 0.5 - r;
    } else if r < -0.25 {
        r = -0.5 - r;
    }
    let x = std::f64::consts::TAU * r;
    let x2 = x * x;
    x * (1.0
        + x2 * (-1.0 / 6.0
            + x2 * (1.0 / 120.0
                + x2 * (-1.0 / 5040.0 + x2 * (1.0 / 362880.0 + x2 * (-1.0 / 39916800.0))))))
}

/// The same to the last digit or so of an f32, which is all a sample can hold. No branches, so a loop
/// of these runs four at a time on ARM.
#[inline]
pub fn sin_turns_f32(t: f64) -> f32 {
    let r = (t - t.round()) as f32; // -0.5..=0.5
    let r = if r.abs() > 0.25 { 0.5f32.copysign(r) - r } else { r };
    let x = std::f32::consts::TAU * r;
    let x2 = x * x;
    x * (1.0 + x2 * (-1.0 / 6.0 + x2 * (1.0 / 120.0 + x2 * (-1.0 / 5040.0 + x2 * (1.0 / 362880.0 - x2 / 39916800.0)))))
}

/// sin(x) for x in radians, by way of `sin_turns`.
#[inline]
pub fn sin(x: f32) -> f32 {
    sin_turns(x as f64 * (1.0 / std::f64::consts::TAU)) as f32
}

/// 2^x, within one part in 10^10, and exact for whole numbers. That is far less than a millionth of a
/// cent, so nothing tuned with it can be heard to drift.
#[inline]
pub fn exp2(x: f64) -> f64 {
    let x = x.clamp(-1000.0, 1000.0);
    let whole = x.round();
    let y = (x - whole) * std::f64::consts::LN_2; // within +/-0.35
    let part = 1.0
        + y * (1.0
            + y * (1.0 / 2.0
                + y * (1.0 / 6.0
                    + y * (1.0 / 24.0
                        + y * (1.0 / 120.0
                            + y * (1.0 / 720.0 + y * (1.0 / 5040.0 + y * (1.0 / 40320.0 + y / 362880.0))))))));
    part * f64::from_bits(((whole as i64 + 1023) as u64) << 52)
}

/// The same as `x % 1.0` for `x` from 0 up, without the library call for the usual case of a phase that
/// has just passed 1.
#[inline]
pub fn wrap(x: f32) -> f32 {
    if x < 1.0 {
        x
    } else if x < 2.0 {
        x - 1.0
    } else {
        x % 1.0
    }
}

/// Where `tanh` below reaches 1 to the last digit of an f32, near enough.
const TANH_END: f32 = 6.0;

/// tanh(x), from the first terms of its continued fraction: within 4e-7 up to 3, where a mix's peaks
/// are, and 2e-5 (94 dB down) beyond, where it is all but flat. No branches, so a loop of these
/// runs four at a time on ARM.
#[inline]
pub fn tanh(x: f32) -> f32 {
    let x = x.clamp(-TANH_END, TANH_END);
    let x2 = x * x;
    let over = x * (34459425.0 + x2 * (4729725.0 + x2 * (135135.0 + x2 * (990.0 + x2))));
    let under = 34459425.0 + x2 * (16216200.0 + x2 * (945945.0 + x2 * (13860.0 + x2 * 45.0)));
    (over / under).clamp(-1.0, 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The furthest `a` gets from `b` over a range.
    fn worst(from: f64, to: f64, a: impl Fn(f64) -> f64, b: impl Fn(f64) -> f64) -> f64 {
        const STEPS: usize = 200_000;
        (0..=STEPS).map(|i| from + (to - from) * i as f64 / STEPS as f64).map(|x| (a(x) - b(x)).abs()).fold(0.0, f64::max)
    }

    #[test]
    fn sin_turns_f32_is_right_to_an_f32() {
        for i in -40000..=40000 {
            let t = i as f64 / 10000.0;
            let exact = (std::f64::consts::TAU * t).sin();
            assert!((sin_turns_f32(t) as f64 - exact).abs() < 3e-7, "{t}");
        }
    }

    #[test]
    fn sines_match_the_library() {
        let tau = std::f64::consts::TAU;
        let turns = worst(-4.01, 4.01, sin_turns, |t| (tau * t).sin());
        assert!(turns < 1e-7, "sin_turns is off by {turns:e}");
        let radians = worst(-30.0, 30.0, |x| sin(x as f32) as f64, |x| (x as f32 as f64).sin());
        assert!(radians < 2e-7, "sin is off by {radians:e}");
    }

    #[test]
    fn powers_of_two_match_the_library() {
        let off = worst(-12.0, 12.0, |x| exp2(x) / 2.0f64.powf(x), |_| 1.0);
        assert!(off < 1e-10, "exp2 is off by {off:e}");
        for n in -40..=40 {
            assert_eq!(exp2(n as f64), 2.0f64.powi(n), "octaves are exact");
        }
    }

    #[test]
    fn tanh_matches_the_library_and_never_passes_one() {
        let off = |from, to| worst(from, to, |x| tanh(x as f32) as f64, |x| (x as f32 as f64).tanh());
        let (near, far) = (off(-3.0, 3.0), off(-60.0, 60.0));
        println!("{near:e} {far:e}");
        assert!(near < 4e-7, "off by {near:e} up to 3");
        assert!(far < 2e-5, "off by {far:e} at most");
        assert!((0..100_000).all(|i| tanh(i as f32 * 1e-3).abs() <= 1.0));
        assert_eq!(tanh(0.0), 0.0);
    }

    #[test]
    fn wrapping_is_exactly_the_remainder() {
        for i in 0..40_000 {
            let x = i as f32 * 1.234e-4;
            assert_eq!(wrap(x), x % 1.0, "{x}");
        }
    }
}
