//! The settings a person can change, and how they become filter controls.

use serde::Deserialize;
use std::fmt::Write;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shape {
    LowShelf,
    Peaking,
    HighShelf,
}

/// One equalizer band. Frequency and Q are fixed; only the gain moves.
#[derive(Clone, Copy, Debug)]
pub struct Band {
    pub shape: Shape,
    pub hz: f64,
    pub q: f64,
}

pub const BAND_COUNT: usize = 6;
pub type Gains = [f64; BAND_COUNT];

/// Measured from the Spotify equalizer this project started from (mean error 0.18 dB).
pub const BANDS: [Band; BAND_COUNT] = [
    Band { shape: Shape::LowShelf, hz: 56.4, q: 1.124 },
    Band { shape: Shape::Peaking, hz: 150.6, q: 0.74 },
    Band { shape: Shape::Peaking, hz: 405.5, q: 0.924 },
    Band { shape: Shape::Peaking, hz: 1062.4, q: 0.512 },
    Band { shape: Shape::Peaking, hz: 2370.4, q: 0.864 },
    Band { shape: Shape::HighShelf, hz: 15240.1, q: 0.789 },
];

/// The gains of the Music preset, in dB.
pub const MUSIC_GAINS: Gains = [6.7, 9.72, 5.67, -1.25, 4.55, 6.89];

pub const GAIN_LIMIT: f64 = 12.0;
pub const LEVEL_MAX: u8 = 10;

/// Music turns the signal down by 3.6 dB to leave room for its highest band, 9.72 dB.
const MUSIC_PREGAIN: f64 = -3.6;
const MUSIC_HIGHEST: f64 = 9.72;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Settings {
    pub kick: u8,
    pub treble: u8,
    pub bass: u8,
    /// Off makes the six bands neutral without forgetting them.
    pub eq: bool,
    pub gains: Gains,
}

impl Default for Settings {
    fn default() -> Self {
        Self { kick: 7, treble: 4, bass: 5, eq: true, gains: MUSIC_GAINS }
    }
}

/// What the settings line may hold. Files written before Boomlet have no `bands`.
#[derive(Deserialize)]
struct Line {
    kick: Option<f64>,
    treble: Option<f64>,
    bass: Option<f64>,
    eq: Option<bool>,
    bands: Option<Vec<f64>>,
}

impl Settings {
    /// The gains that are heard: all zero while the equalizer is off.
    pub fn heard_gains(&self) -> Gains {
        if self.eq {
            self.gains
        } else {
            [0.0; BAND_COUNT]
        }
    }

    /// Two settings that sound the same are the same to a person, whatever an equalizer that is off remembers.
    pub fn sounds_like(&self, other: &Self) -> bool {
        let close = self.heard_gains().iter().zip(other.heard_gains()).all(|(a, b)| (a - b).abs() < 0.005);
        close && (self.kick, self.treble, self.bass) == (other.kick, other.treble, other.bass)
    }

    /// Reads the JSON of a settings line. Values out of range are brought back into it.
    pub fn from_json(text: &str) -> Option<Self> {
        let line: Line = serde_json::from_str(text).ok()?;
        let base = Self::default();
        let level = |v: Option<f64>, or: u8| v.map_or(or, |v| v.clamp(0.0, f64::from(LEVEL_MAX)).round() as u8);
        let mut gains = MUSIC_GAINS;
        if let Some(bands) = line.bands.filter(|b| b.len() == BAND_COUNT) {
            for (gain, value) in gains.iter_mut().zip(bands) {
                *gain = tidy_gain(value);
            }
        }
        Some(Self {
            kick: level(line.kick, base.kick),
            treble: level(line.treble, base.treble),
            bass: level(line.bass, base.bass),
            eq: line.eq.unwrap_or(false),
            gains,
        })
    }

    /// The JSON of a settings line, spaced as Python's `json.dumps` spaces it. The bands are left out while they are
    /// Music's, so a file with the original settings is identical to the one the Python program wrote.
    pub fn to_json(&self) -> String {
        let mut out = format!(
            "{{\"kick\": {}, \"treble\": {}, \"bass\": {}, \"eq\": {}",
            self.kick, self.treble, self.bass, self.eq
        );
        if self.gains != MUSIC_GAINS {
            let list: Vec<String> = self.gains.iter().map(|g| format!("{g:?}")).collect();
            let _ = write!(out, ", \"bands\": [{}]", list.join(", "));
        }
        out.push('}');
        out
    }

    /// The turn-down before the equalizer, in dB. It follows the highest band, so moving between presets does not make
    /// the volume jump. For Music it is exactly the original -3.6 dB.
    pub fn pregain(&self) -> f64 {
        let highest = self.heard_gains().into_iter().fold(0.0, f64::max);
        MUSIC_PREGAIN * (highest / MUSIC_HIGHEST)
    }

    /// The controls of the equalizer, for one of its two paths (see `chain`), as `node:Control` and value.
    pub fn eq_controls(&self, path: Path) -> Vec<(String, f64)> {
        let pregain = decibels(self.pregain());
        let mut out = Vec::new();
        for c in ['L', 'R'] {
            out.push((format!("eqpre{c}{}:Mult", path.tag()), round4(pregain)));
            for (i, gain) in self.heard_gains().into_iter().enumerate() {
                out.push((format!("eq{}{c}{}:Gain", i + 1, path.tag()), round4(gain)));
            }
        }
        out
    }

    /// The controls of the kick, treble and bass levels.
    pub fn level_controls(&self) -> Vec<(String, f64)> {
        let (k, t, b) = (f64::from(self.kick), f64::from(self.treble), f64::from(self.bass));
        let mut out = vec![
            ("kickgain:Min".to_owned(), 1.0 - 0.07 * k),
            ("kickgain:Max".to_owned(), 1.0 + 0.08 * k),
            ("snapgain:Max".to_owned(), 1.0 + 0.05 * k + 0.05 * t),
        ];
        for c in ['L', 'R'] {
            out.push((format!("lowlvl{c}:Mult"), decibels((b - 5.0) * 1.2 + 1.2)));
            out.push((format!("sum{c}:Gain 4"), 0.2 * b));
            out.push((format!("pres{c}:Gain"), 0.35 * k + 0.25 * t));
            out.push((format!("air{c}:Gain"), 1.1 * t));
        }
        for (_, value) in &mut out {
            *value = round4(*value);
        }
        out
    }
}

/// The equalizer exists twice so it can change without a click; one path is heard at a time.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Path {
    A,
    B,
}

impl Path {
    /// What the names of this path's filters end with.
    pub fn tag(self) -> &'static str {
        match self {
            Self::A => "",
            Self::B => "b",
        }
    }

    pub fn other(self) -> Self {
        match self {
            Self::A => Self::B,
            Self::B => Self::A,
        }
    }
}

fn decibels(db: f64) -> f64 {
    10f64.powf(db / 20.0)
}

/// Four decimals, rounded as Python's `round` does.
fn round4(value: f64) -> f64 {
    format!("{value:.4}").parse::<f64>().unwrap_or(value) + 0.0
}

/// A gain a band can have: within ±12 dB, two decimals, never negative zero.
pub fn tidy_gain(value: f64) -> f64 {
    if !value.is_finite() {
        return 0.0;
    }
    (value.clamp(-GAIN_LIMIT, GAIN_LIMIT) * 100.0).round() / 100.0 + 0.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn music_line_is_the_original_one() {
        let line = r#"{"kick": 7, "treble": 4, "bass": 5, "eq": true}"#;
        assert_eq!(Settings::default().to_json(), line);
        assert_eq!(Settings::from_json(line), Some(Settings::default()));
    }

    #[test]
    fn bands_survive_a_round_trip() {
        let s = Settings { gains: [0.0, 6.0, 3.5, -0.5, 4.5, 3.0], kick: 1, ..Settings::default() };
        assert_eq!(Settings::from_json(&s.to_json()), Some(s));
    }

    #[test]
    fn broken_or_wild_values_stay_in_range() {
        let s = Settings::from_json(r#"{"kick": 99, "treble": -3, "bands": [40, -40, 0, 0, 0, -0.0]}"#).unwrap();
        assert_eq!((s.kick, s.treble, s.bass, s.eq), (10, 0, 5, false));
        assert_eq!(s.gains, [12.0, -12.0, 0.0, 0.0, 0.0, 0.0]);
        assert!(s.gains[5].is_sign_positive());
        assert_eq!(Settings::from_json("not json"), None);
        assert_eq!(Settings::from_json(r#"{"bands": [1, 2]}"#).unwrap().gains, MUSIC_GAINS);
    }

    #[test]
    fn pregain_follows_the_highest_band() {
        let mut s = Settings::default();
        assert_eq!(s.pregain(), -3.6);
        s.eq = false;
        assert_eq!(s.pregain(), 0.0);
        s = Settings { eq: true, gains: [-3.0; 6], ..s };
        assert_eq!(s.pregain(), 0.0);
        s.gains[2] = 12.0;
        assert!((s.pregain() + 4.444).abs() < 0.001);
    }

    #[test]
    fn an_equalizer_that_is_off_sounds_flat() {
        let off = Settings { eq: false, ..Settings::default() };
        let flat = Settings { gains: [0.0; 6], ..Settings::default() };
        assert!(off.sounds_like(&flat));
        assert!(!off.sounds_like(&Settings::default()));
    }
}
