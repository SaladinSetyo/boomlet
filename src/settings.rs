//! The settings a person can change, and how they become filter controls.

use crate::device::Kind;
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
    /// What these settings are for; it decides which filters there are and what the levels do.
    pub kind: Kind,
    pub kick: u8,
    pub treble: u8,
    pub bass: u8,
    /// How wide the sound is, or on headphones how far in front of you. The laptop's own speaker has none.
    pub space: u8,
    /// Off makes the six bands neutral without forgetting them.
    pub eq: bool,
    pub gains: Gains,
}

/// The Music preset of the laptop's speaker.
impl Default for Settings {
    fn default() -> Self {
        Self { kind: Kind::Laptop, kick: 7, treble: 4, bass: 5, space: 0, eq: true, gains: MUSIC_GAINS }
    }
}

/// What the settings line may hold. Files written before Boomlet have no `bands`, and only outputs other than the laptop's
/// speaker have a `kind` and `space`.
#[derive(Deserialize)]
struct Line {
    kind: Option<String>,
    space: Option<f64>,
    kick: Option<f64>,
    treble: Option<f64>,
    bass: Option<f64>,
    eq: Option<bool>,
    bands: Option<Vec<f64>>,
}

impl Settings {
    /// The sound as it is: for the laptop's speaker its Music preset, for anything else no change at all.
    pub fn start(kind: Kind) -> Self {
        match kind {
            Kind::Laptop => Self::default(),
            _ => Self { kind, kick: 0, treble: 0, bass: 0, space: 0, eq: true, gains: [0.0; BAND_COUNT] },
        }
    }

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
        let levels = |s: &Self| (s.kick, s.treble, s.bass, s.space);
        close && levels(self) == levels(other) && self.kind.shares_presets_with(other.kind)
    }

    /// Reads the JSON of a settings line. Values out of range are brought back into it.
    pub fn from_json(text: &str) -> Option<Self> {
        let line: Line = serde_json::from_str(text).ok()?;
        let kind = line.kind.as_deref().and_then(Kind::from_key).unwrap_or(Kind::Laptop);
        let base = Self::start(kind);
        let level = |v: Option<f64>, or: u8| v.map_or(or, |v| v.clamp(0.0, f64::from(LEVEL_MAX)).round() as u8);
        let mut gains = base.gains;
        if let Some(bands) = line.bands.filter(|b| b.len() == BAND_COUNT) {
            for (gain, value) in gains.iter_mut().zip(bands) {
                *gain = tidy_gain(value);
            }
        }
        Some(Self {
            kind,
            kick: level(line.kick, base.kick),
            treble: level(line.treble, base.treble),
            bass: level(line.bass, base.bass),
            space: if kind == Kind::Laptop { 0 } else { level(line.space, base.space) },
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
        if self.kind != Kind::Laptop {
            let _ = write!(out, ", \"kind\": \"{}\", \"space\": {}", self.kind.key(), self.space);
        }
        if self.gains != Self::start(self.kind).gains {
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
        match self.kind {
            Kind::Laptop => MUSIC_PREGAIN * (highest / MUSIC_HIGHEST),
            // Good headphones and speakers show it when a limiter works, so more room is left for what is turned up.
            _ => -(0.6 * highest + 0.3 * BASS_DB * f64::from(self.bass)),
        }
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
            if self.kind != Kind::Laptop {
                for (name, gain) in self.outside_tone() {
                    out.push((format!("{name}{c}{}:Gain", path.tag()), round4(gain)));
                }
            }
        }
        out
    }

    /// Whether an output other than the laptop's speaker is left exactly as it is.
    pub fn is_untouched(&self) -> bool {
        let levels = [self.kick, self.treble, self.bass, self.space];
        self.kind != Kind::Laptop && levels == [0; 4] && self.heard_gains() == [0.0; BAND_COUNT]
    }

    /// The control that chooses which path is heard. On the laptop's speaker it is a mixer that is moved step by step; on
    /// other outputs one gain that glides by itself.
    pub fn path_controls(&self, path: Path) -> Vec<(String, f64)> {
        let second = path == Path::B;
        if self.kind != Kind::Laptop {
            return vec![("pick:Add".to_owned(), if second { FULL } else { 0.0 })];
        }
        let (a, b) = if second { (0.0, 1.0) } else { (1.0, 0.0) };
        ['L', 'R'].iter().flat_map(|c| [(format!("swap{c}:Gain 1"), a), (format!("swap{c}:Gain 2"), b)]).collect()
    }

    /// The controls of the kick, treble, bass and space levels.
    pub fn level_controls(&self) -> Vec<(String, f64)> {
        let mut out = if self.kind == Kind::Laptop { self.laptop_levels() } else { self.outside_levels() };
        for (_, value) in &mut out {
            *value = round4(*value);
        }
        out
    }

    fn laptop_levels(&self) -> Vec<(String, f64)> {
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
        out
    }

    /// Bass and treble of an output other than the laptop's speaker. They are filters inside the two paths, so they
    /// change as smoothly as the bands do.
    fn outside_tone(&self) -> [(&'static str, f64); 3] {
        let (k, t, b) = (f64::from(self.kick), f64::from(self.treble), f64::from(self.bass));
        [("full", BASS_DB * b), ("pres", 0.15 * k + 0.2 * t), ("air", 0.8 * t)]
    }

    /// How much of each part is heard. These are gains that glide to a new value; everything at 0 leaves the sound as
    /// it is.
    fn outside_levels(&self) -> Vec<(String, f64)> {
        let (k, t, s) = (f64::from(self.kick), f64::from(self.treble), f64::from(self.space));
        let (worn, apart) = if self.kind == Kind::Headphones { (s, 0.0) } else { (0.0, s) };
        let mut parts = vec![
            ("shaped", if self.is_untouched() { 0.0 } else { FULL }),
            ("kick", 0.1 * k),
            ("snap", 0.05 * (k + t)),
            ("cross", 0.045 * worn),
            ("room", 0.02 * worn),
            ("wide", 0.05 * apart),
        ];
        if self.kind == Kind::Speakers {
            let b = f64::from(self.bass);
            parts.extend([("deep", 0.37 * b), ("lift", 0.05 * b)]);
        } else {
            // Nothing of this up to bass 4, all of it from 8, and more of the octave up to 10.
            let over = (f64::from(self.bass) - 4.0).max(0.0);
            let full = (over / 4.0).min(1.0);
            parts.extend([
                ("deep", 0.9 * over),
                ("floor", 0.8 * full * full),
                ("beat", 1.2 * full),
                ("share", 0.8 * full),
            ]);
        }
        parts.iter().map(|(name, value)| (format!("{name}:Add"), *value)).collect()
    }
}

/// Fully open, for a gain that glides. It is a little over 1 because the filter that smooths it is not exact; the chain
/// stops it at 1.
const FULL: f64 = 1.05;

/// What one step of Bass adds below 200 Hz on outputs other than the laptop's speaker, in dB.
const BASS_DB: f64 = 0.8;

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
    fn other_outputs_say_what_they_are() {
        let s = Settings { space: 4, kick: 2, gains: [1.0; 6], ..Settings::start(Kind::Headphones) };
        assert_eq!(Settings::from_json(&s.to_json()), Some(s));
        assert!(s.to_json().contains(r#""kind": "headphones", "space": 4"#));
        let plain = Settings::from_json(r#"{"kind": "speakers", "eq": true}"#).unwrap();
        assert_eq!(plain, Settings::start(Kind::Speakers));
        // A laptop has no space, whatever a file says.
        assert_eq!(Settings::from_json(r#"{"space": 9, "eq": true}"#), Some(Settings::default()));
    }

    #[test]
    fn a_start_on_another_output_changes_nothing() {
        for kind in [Kind::Headphones, Kind::Speakers] {
            let s = Settings::start(kind);
            assert_eq!(s.pregain(), 0.0);
            for (name, value) in s.level_controls() {
                assert_eq!(value, 0.0, "{name}");
            }
            for (name, value) in s.eq_controls(Path::A) {
                assert_eq!(value, if name.contains("Mult") { 1.0 } else { 0.0 }, "{name}");
            }
            assert!(s.is_untouched());
        }
    }

    #[test]
    fn headphones_get_the_octave_from_bass_5_up() {
        let level = |bass, name: &str| {
            let levels = Settings { bass, ..Settings::start(Kind::Headphones) }.level_controls();
            levels.into_iter().find(|(n, _)| n == name).unwrap().1
        };
        for name in ["deep:Add", "floor:Add", "beat:Add", "share:Add"] {
            assert_eq!(level(4, name), 0.0, "{name}");
            assert!(level(5, name) > 0.0 && level(8, name) > level(5, name), "{name}");
        }
    }

    #[test]
    fn presets_of_the_laptop_never_match_another_output() {
        let laptop = Settings { kick: 0, treble: 0, bass: 0, gains: [0.0; 6], ..Settings::default() };
        assert!(!laptop.sounds_like(&Settings::start(Kind::Headphones)));
        assert!(Settings::start(Kind::Speakers).sounds_like(&Settings::start(Kind::Headphones)));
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
