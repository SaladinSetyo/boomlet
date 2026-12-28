//! Presets: three made for this speaker and one flat, plus the ones you save.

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

    pub fn settings(self) -> Settings {
        let (gains, kick, treble, bass) = match self {
            Self::Music => (MUSIC_GAINS, 7, 4, 5),
            Self::Film => ([5.0, 7.5, 4.0, -1.0, 5.0, 5.5], 5, 4, 5),
            Self::Podcast => ([0.0, 6.0, 3.5, -0.5, 4.5, 3.0], 1, 3, 4),
            // Bass 4 is the level that leaves the low band as it is; 0 would take 4.8 dB away.
            Self::Flat => ([0.0; BAND_COUNT], 0, 0, 4),
        };
        Settings { kick, treble, bass, eq: true, gains }
    }
}

fn same(a: &str, b: &str) -> bool {
    a.trim().to_lowercase() == b.trim().to_lowercase()
}

/// The preset whose sound `settings` is, built-in ones first.
pub fn matching(settings: &Settings, own: &[Preset]) -> Option<String> {
    let built_in = BuiltIn::ALL.iter().find(|p| p.settings().sounds_like(settings)).map(|p| p.name().to_owned());
    built_in.or_else(|| own.iter().find(|p| p.settings.sounds_like(settings)).map(|p| p.name.clone()))
}

/// Finds a preset by name, ignoring case.
pub fn find(name: &str, own: &[Preset]) -> Option<Settings> {
    let built_in = BuiltIn::ALL.iter().find(|p| same(p.name(), name)).map(|p| p.settings());
    built_in.or_else(|| own.iter().find(|p| same(&p.name, name)).map(|p| p.settings))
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
    match own.iter_mut().find(|p| same(&p.name, name)) {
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
        assert_eq!(BuiltIn::Music.settings(), Settings::default());
    }

    #[test]
    fn a_sound_is_matched_to_its_preset() {
        let mut own = vec![];
        let mut s = BuiltIn::Film.settings();
        assert_eq!(matching(&s, &own).as_deref(), Some("Film"));
        s.kick = 9;
        assert_eq!(matching(&s, &own), None);
        put(&mut own, " Late night ", s).unwrap();
        assert_eq!(matching(&s, &own).as_deref(), Some("Late night"));
        assert_eq!(find("LATE night", &own), Some(s));
    }

    #[test]
    fn names_are_checked_and_replaced() {
        let mut own = vec![];
        assert_eq!(put(&mut own, "  ", Settings::default()), Err(BadName::Empty));
        assert_eq!(put(&mut own, "music", Settings::default()), Err(BadName::BuiltIn));
        put(&mut own, "Mine", Settings::default()).unwrap();
        put(&mut own, "mine", BuiltIn::Flat.settings()).unwrap();
        assert_eq!(own.len(), 1);
        assert_eq!(own[0].settings, BuiltIn::Flat.settings());
    }
}
