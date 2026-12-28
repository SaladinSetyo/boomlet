//! The line the window draws: what the six bands do together at each frequency.

use crate::settings::{Band, Gains, Shape, BANDS};
use std::f64::consts::TAU;

const RATE: f64 = 48_000.0;

/// The gain of one band at `hz`, in dB. The same formulas (Audio EQ Cookbook) as PipeWire's biquads.
fn band_db(band: &Band, gain: f64, hz: f64) -> f64 {
    if gain == 0.0 {
        return 0.0;
    }
    let a = 10f64.powf(gain / 40.0);
    let (sin, cos) = (TAU * band.hz / RATE).sin_cos();
    let alpha = sin / (2.0 * band.q);
    let (up, down, root) = (a + 1.0, a - 1.0, 2.0 * a.sqrt() * alpha);
    let (b, d) = match band.shape {
        Shape::Peaking => {
            ([1.0 + alpha * a, -2.0 * cos, 1.0 - alpha * a], [1.0 + alpha / a, -2.0 * cos, 1.0 - alpha / a])
        }
        Shape::LowShelf => (
            [a * (up - down * cos + root), 2.0 * a * (down - up * cos), a * (up - down * cos - root)],
            [up + down * cos + root, -2.0 * (down + up * cos), up + down * cos - root],
        ),
        Shape::HighShelf => (
            [a * (up + down * cos + root), -2.0 * a * (down + up * cos), a * (up + down * cos - root)],
            [up - down * cos + root, 2.0 * (down - up * cos), up - down * cos - root],
        ),
    };
    // The squared size of b0 + b1/z + b2/z² on the unit circle.
    let w = TAU * hz / RATE;
    let size = |c: [f64; 3]| {
        let re = c[0] + c[1] * w.cos() + c[2] * (2.0 * w).cos();
        let im = c[1] * w.sin() + c[2] * (2.0 * w).sin();
        re * re + im * im
    };
    10.0 * (size(b) / size(d)).log10()
}

/// The gain of all six bands together at `hz`, in dB.
pub fn curve_db(gains: &Gains, hz: f64) -> f64 {
    BANDS.iter().zip(gains).map(|(band, &gain)| band_db(band, gain, hz)).sum()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::MUSIC_GAINS;

    #[test]
    fn music_curve_matches_the_measured_one() {
        // From the Python analysis that made the preset, before the 3.6 dB turn-down.
        let known = [
            (60., 5.6),
            (100., 6.5),
            (150., 10.2),
            (300., 8.3),
            (1000., 1.7),
            (2400., 4.2),
            (8000., 0.4),
            (15000., 3.2),
        ];
        for (hz, db) in known {
            assert!((curve_db(&MUSIC_GAINS, hz) - db).abs() < 0.06, "{hz} Hz: {}", curve_db(&MUSIC_GAINS, hz));
        }
    }

    #[test]
    fn flat_is_flat() {
        assert_eq!(curve_db(&[0.0; 6], 440.0), 0.0);
    }
}
