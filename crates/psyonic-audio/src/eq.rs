//! Lock-free, zero-allocation 5-band peaking biquad equalizer for RT audio callbacks.
//!
//! # Real-Time Safety Contract
//!
//! All types in this module are stack-allocated `Copy` structs with zero heap allocations,
//! zero locks, zero `unsafe`, and zero panics.

use std::f32::consts::PI;

/// Center frequencies (Hz) for the 5-band equalizer.
pub const EQ_BAND_FREQS_HZ: [f32; 5] = [60.0, 230.0, 910.0, 3_600.0, 14_000.0];

const DEFAULT_Q: f32 = 1.0;

/// Single stereo-channel biquad filter using Direct Form II transposed topology.
#[derive(Debug, Clone, Copy)]
pub struct Biquad {
    b0: f32,
    b1: f32,
    b2: f32,
    a1: f32,
    a2: f32,
    z1: f32,
    z2: f32,
}

impl Biquad {
    /// Returns a transparent identity filter passing input samples unchanged.
    #[must_use]
    pub const fn identity() -> Self {
        Self {
            b0: 1.0,
            b1: 0.0,
            b2: 0.0,
            a1: 0.0,
            a2: 0.0,
            z1: 0.0,
            z2: 0.0,
        }
    }

    /// Computes peaking EQ filter coefficients using the Audio EQ Cookbook formulas.
    #[must_use]
    pub fn peaking(sample_rate_hz: f32, freq_hz: f32, q: f32, gain_db: f32) -> Self {
        if gain_db.abs() < 0.01 || sample_rate_hz <= 0.0 || freq_hz >= sample_rate_hz * 0.49 {
            return Self::identity();
        }
        let a = 10.0_f32.powf(gain_db / 40.0);
        let omega = 2.0 * PI * freq_hz / sample_rate_hz;
        let sin_w = omega.sin();
        let cos_w = omega.cos();
        let alpha = sin_w / (2.0 * q.max(0.1));

        let b0 = 1.0 + alpha * a;
        let b1 = -2.0 * cos_w;
        let b2 = 1.0 - alpha * a;
        let a0 = 1.0 + alpha / a;
        let a1 = -2.0 * cos_w;
        let a2 = 1.0 - alpha / a;

        Self {
            b0: b0 / a0,
            b1: b1 / a0,
            b2: b2 / a0,
            a1: a1 / a0,
            a2: a2 / a0,
            z1: 0.0,
            z2: 0.0,
        }
    }

    /// Clears internal delay state to zero (call on flush/seek).
    pub const fn reset(&mut self) {
        self.z1 = 0.0;
        self.z2 = 0.0;
    }

    /// Processes a single sample (RT-safe).
    #[inline]
    pub fn process(&mut self, x: f32) -> f32 {
        let y = self.b0.mul_add(x, self.z1);
        self.z1 = self.b1.mul_add(x, self.z2) - self.a1 * y;
        self.z2 = self.b2 * x - self.a2 * y;
        y
    }
}

/// Stereo 5-band peaking equalizer running directly inside the audio callback.
#[derive(Debug, Clone, Copy)]
pub struct FiveBandEq {
    filters: [[Biquad; 5]; 2],
}

impl FiveBandEq {
    /// Creates a flat (identity) 5-band equalizer for `sample_rate_hz`.
    #[must_use]
    pub fn new(sample_rate_hz: f32) -> Self {
        let mut eq = Self {
            filters: [[Biquad::identity(); 5]; 2],
        };
        eq.configure(sample_rate_hz, [0; 5]);
        eq
    }

    /// Recomputes coefficients for all 5 bands across both stereo channels (zero alloc).
    pub fn configure(&mut self, sample_rate_hz: f32, bands_db: [i8; 5]) {
        for band in 0..5 {
            let gain_db = f32::from(bands_db[band].clamp(-12, 12));
            let coeffs =
                Biquad::peaking(sample_rate_hz, EQ_BAND_FREQS_HZ[band], DEFAULT_Q, gain_db);
            self.filters[0][band].b0 = coeffs.b0;
            self.filters[0][band].b1 = coeffs.b1;
            self.filters[0][band].b2 = coeffs.b2;
            self.filters[0][band].a1 = coeffs.a1;
            self.filters[0][band].a2 = coeffs.a2;

            self.filters[1][band].b0 = coeffs.b0;
            self.filters[1][band].b1 = coeffs.b1;
            self.filters[1][band].b2 = coeffs.b2;
            self.filters[1][band].a1 = coeffs.a1;
            self.filters[1][band].a2 = coeffs.a2;
        }
    }

    /// Resets all filter delay registers (call on flush or seek).
    pub const fn reset(&mut self) {
        let mut ch = 0;
        while ch < 2 {
            let mut band = 0;
            while band < 5 {
                self.filters[ch][band].reset();
                band += 1;
            }
            ch += 1;
        }
    }

    /// Processes a single sample on `channel` (`0` = left, `1` = right; higher channels wrap).
    #[inline]
    pub fn process_sample(&mut self, channel: usize, mut x: f32) -> f32 {
        let ch = channel & 1;
        for filter in &mut self.filters[ch] {
            x = filter.process(x);
        }
        x
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rms_of_sine(eq: &mut FiveBandEq, sample_rate_hz: f32, freq_hz: f32) -> f32 {
        eq.reset();
        let total = 4_800_usize;
        let skip = 1_200_usize;
        let mut sum_sq = 0.0_f32;
        let mut count = 0_usize;
        for i in 0..total {
            let idx_f32 = f32::from(u16::try_from(i).unwrap_or(u16::MAX));
            let t = idx_f32 / sample_rate_hz;
            let sample = (2.0 * PI * freq_hz * t).sin() * 0.25;
            let out = eq.process_sample(0, sample);
            if i >= skip {
                sum_sq += out * out;
                count += 1;
            }
        }
        let denom = f32::from(u16::try_from(count).unwrap_or(1));
        (sum_sq / denom).sqrt()
    }

    #[test]
    fn flat_eq_is_transparent() {
        let mut eq = FiveBandEq::new(48_000.0);
        for sample in [0.0_f32, 0.25, -0.5, 0.75, -0.125] {
            assert!((eq.process_sample(0, sample) - sample).abs() < 1e-6);
        }
    }

    #[test]
    fn bass_boost_amplifies_60hz_relative_to_10khz() {
        let mut eq = FiveBandEq::new(48_000.0);
        eq.configure(48_000.0, [10, 0, 0, 0, 0]);
        let low = rms_of_sine(&mut eq, 48_000.0, 60.0);
        let high = rms_of_sine(&mut eq, 48_000.0, 10_000.0);
        assert!(low > high * 2.0, "expected low={low} >> high={high}");
    }
}
