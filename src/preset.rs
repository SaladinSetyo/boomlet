//! Presets: Music, Film, Podcast and Flat, plus the ones you save. The laptop's speaker has its own version of each.

use crate::device::Kind;
use crate::settings::{Settings, BAND_COUNT, MUSIC_GAINS};

#[derive(Clone, Debug, PartialEq)]
pub struct Preset {
    pub name: String,
    pub settings: Settings,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BuiltIn {
    Music,
    Film,
    Podcast,
    Flat,
}

impl BuiltIn {
    pub const ALL: [Self; 4] = [Self::Music, Self::Film, Self::Podcast, Self::Flat];

    /// The English name; it is also what the command line accepts.
    pub fn name(self) -> &'static str {
        match self {
            Self::Music => "Music",
            Self::Film => "Film",
            Self::Podcast => "Podcast",
            Self::Flat => "Flat",
        }
    }

    pub fn settings(self, kind: Kind) -> Settings {
        if kind != Kind::Laptop {
            return self.outside(kind);
        }
        let (gains, kick, treble, bass) = match self {
            Self::Music => (MUSIC_GAINS, 7, 4, 5),
            Self::Film => ([11.0, 11.0, 4.0, -0.5, 6.0, 7.0], 9, 6, 7),
            Self::Podcast => ([3.0, 9.0, 4.5, 0.0, 5.0, 4.0], 2, 4, 5),
            // Bass 4 is the level that leaves the low band as it is; 0 would take 4.8 dB away.
            Self::Flat => ([0.0; BAND_COUNT], 0, 0, 4),
        };
        Settings { kind, kick, treble, bass, space: 0, eq: true, gains }
    }

    /// Headphones and speakers have bass and treble of their own, so these touch the equalizer lightly.
    fn outside(self, kind: Kind) -> Settings {
        let (gains, kick, treble, bass, space) = match self {
            // The three for speakers were chosen by ear on a box that plays from 50 Hz.
            Self::Music if kind == Kind::Speakers => ([3.3, 5.6, -1.0, 0.5, 1.5, 2.0], 10, 6, 7, 3),
            Self::Film if kind == Kind::Speakers => ([4.5, 2.0, -1.5, 1.0, 3.0, 0.5], 8, 2, 7, 8),
            Self::Podcast if kind == Kind::Speakers => ([-1.5, 2.0, 0.0, 0.5, 2.0, 0.0], 0, 1, 2, 1),
            Self::Music => ([2.0, 1.0, -0.5, 0.0, 1.0, 2.0], 3, 2, 3, 3),
            // Film and Podcast for headphones were chosen by ear on AirPods Pro.
            Self::Film => ([6.0, 4.0, -1.5, 1.5, 3.5, 3.5], 10, 6, 9, 10),
            Self::Podcast => ([-1.0, 0.5, 0.5, 1.0, 2.5, 1.0], 1, 3, 1, 6),
            Self::Flat => return Settings::start(kind),
        };
        Settings { kind, kick, treble, bass, space, eq: true, gains }
    }
}

fn same(a: &str, b: &str) -> bool {
    a.trim().to_lowercase() == b.trim().to_lowercase()
}

/// The presets of your own that can be used on this kind of output.
pub fn usable(own: &[Preset], kind: Kind) -> impl Iterator<Item = &Preset> {
    own.iter().filter(move |p| p.settings.kind.shares_presets_with(kind))
}

/// The preset whose sound `settings` is, built-in ones first.
pub fn matching(settings: &Settings, own: &[Preset]) -> Option<String> {
    let kind = settings.kind;
    let built_in = BuiltIn::ALL.iter().find(|p| p.settings(kind).sounds_like(settings)).map(|p| p.name().to_owned());
    built_in.or_else(|| usable(own, kind).find(|p| p.settings.sounds_like(settings)).map(|p| p.name.clone()))
}

/// Finds a preset for this kind of output by name, ignoring case.
pub fn find(name: &str, kind: Kind, own: &[Preset]) -> Option<Settings> {
    let built_in = BuiltIn::ALL.iter().find(|p| same(p.name(), name)).map(|p| p.settings(kind));
    built_in.or_else(|| usable(own, kind).find(|p| same(&p.name, name)).map(|p| Settings { kind, ..p.settings }))
}

/// Why a name cannot be used for a preset of your own.
#[derive(Debug, PartialEq, Eq)]
pub enum BadName {
    Empty,
    BuiltIn,
}

/// Adds a preset, or replaces the one that already has this name.
pub fn put(own: &mut Vec<Preset>, name: &str, settings: Settings) -> Result<(), BadName> {
    let name = name.trim();
    if name.is_empty() {
        return Err(BadName::Empty);
    }
    if BuiltIn::ALL.iter().any(|p| same(p.name(), name)) {
        return Err(BadName::BuiltIn);
    }
    match own.iter_mut().find(|p| same(&p.name, name) && p.settings.kind.shares_presets_with(settings.kind)) {
        Some(old) => old.settings = settings,
        None => own.push(Preset { name: name.to_owned(), settings }),
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn music_is_the_default() {
        assert_eq!(BuiltIn::Music.settings(Kind::Laptop), Settings::default());
    }

    #[test]
    fn a_sound_is_matched_to_its_preset() {
        let mut own = vec![];
        let mut s = BuiltIn::Film.settings(Kind::Laptop);
        assert_eq!(matching(&s, &own).as_deref(), Some("Film"));
        s.kick = 2;
        assert_eq!(matching(&s, &own), None);
        put(&mut own, " Late night ", s).unwrap();
        assert_eq!(matching(&s, &own).as_deref(), Some("Late night"));
        assert_eq!(find("LATE night", Kind::Laptop, &own), Some(s));
    }

    #[test]
    fn names_are_checked_and_replaced() {
        let mut own = vec![];
        assert_eq!(put(&mut own, "  ", Settings::default()), Err(BadName::Empty));
        assert_eq!(put(&mut own, "music", Settings::default()), Err(BadName::BuiltIn));
        put(&mut own, "Mine", Settings::default()).unwrap();
        put(&mut own, "mine", BuiltIn::Flat.settings(Kind::Laptop)).unwrap();
        assert_eq!(own.len(), 1);
        assert_eq!(own[0].settings, BuiltIn::Flat.settings(Kind::Laptop));
    }
    #[test]
    fn the_laptop_and_other_outputs_keep_their_presets_apart() {
        let mut own = vec![];
        let night = Settings { kick: 9, ..Settings::default() };
        let soft = Settings { space: 5, ..Settings::start(Kind::Headphones) };
        put(&mut own, "Night", night).unwrap();
        put(&mut own, "Night", soft).unwrap();
        assert_eq!(own.len(), 2);
        assert_eq!(find("night", Kind::Laptop, &own), Some(night));
        // A preset made on headphones works on speakers too, and stays a speaker's sound there.
        let there = find("night", Kind::Speakers, &own).unwrap();
        assert_eq!((there.kind, there.space), (Kind::Speakers, 5));
        assert_eq!(matching(&there, &own).as_deref(), Some("Night"));
        for preset in BuiltIn::ALL {
            let made = preset.settings(Kind::Speakers);
            assert_eq!(matching(&made, &own).as_deref(), Some(preset.name()));
        }
        assert!(BuiltIn::Flat.settings(Kind::Headphones).is_untouched());
    }
}
