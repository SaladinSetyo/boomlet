//! The terminal command. It uses the same engine and the same settings file as the window.

use crate::i18n::{fill, gettext};
use boomlet::pipewire::{self, Error, Output};
use boomlet::preset::{self, BuiltIn};
use boomlet::settings::{tidy_gain, Settings, BANDS, GAIN_LIMIT, LEVEL_MAX, MUSIC_GAINS};
use boomlet::store;
use std::process::ExitCode;

fn usage() -> String {
    gettext(
        "Boomlet: speaker tuning for the MSI Prestige 16 AI+

boomlet                     open the window
boomlet status              show what is active
boomlet on | off            use the effect, or hear the original sound (on again at every login)
boomlet preset              list the presets
boomlet preset NAME         switch to a preset
boomlet kick 0-10           how hard kicks hit
boomlet treble 0-10         how clear the treble is
boomlet bass 0-10           how full the bass is
boomlet band HZ DB          move one equalizer band: 60, 150, 400, 1000, 2400 or 15000 Hz, -12 to 12 dB
boomlet eq on | off         use the six equalizer bands, or leave them flat
boomlet reset               go back to the Music preset
boomlet --version           show the version",
    )
}

/// What went wrong, in the reader's language, with what to do about it.
pub fn explain(error: &Error) -> String {
    match error {
        Error::NotLoaded => gettext("The effect is not loaded. Start it with: systemctl --user restart filter-chain"),
        Error::OtherComputer => {
            gettext("This computer does not have the speaker Boomlet is made for, so nothing is changed.")
        }
        other => other.to_string(),
    }
}

/// The band whose usual name, such as 60 or 2.4k, is nearest to `text`.
fn band_index(text: &str) -> Option<usize> {
    let text = text.to_lowercase().replace("hz", "");
    let (number, scale) = match text.strip_suffix('k') {
        Some(number) => (number, 1000.0),
        None => (text.as_str(), 1.0),
    };
    let hz = number.trim().parse::<f64>().ok().filter(|hz| *hz > 0.0)? * scale;
    let distance = |i: usize| (BANDS[i].hz / hz).log2().abs();
    (0..BANDS.len()).min_by(|&a, &b| distance(a).total_cmp(&distance(b))).filter(|&i| distance(i) < 0.5)
}

enum Change {
    To(Settings),
    Wrong,
}

fn change(now: Settings, words: &[&str]) -> Change {
    let level = |text: &str| text.parse::<u8>().ok().filter(|v| *v <= LEVEL_MAX);
    let next = match *words {
        ["reset"] => Some(Settings::default()),
        ["kick", v] => level(v).map(|kick| Settings { kick, ..now }),
        ["treble", v] => level(v).map(|treble| Settings { treble, ..now }),
        ["bass", v] => level(v).map(|bass| Settings { bass, ..now }),
        ["eq", v @ ("on" | "off")] => Some(Settings { eq: v == "on", ..now }),
        ["band", hz, db] => band_index(hz).and_then(|i| {
            let db = db.replace(',', ".").parse::<f64>().ok().filter(|db| db.abs() <= GAIN_LIMIT)?;
            let mut gains = now.heard_gains();
            gains[i] = tidy_gain(db);
            Some(Settings { eq: true, gains, ..now })
        }),
        ["preset", ref name @ ..] if !name.is_empty() => preset::find(&name.join(" "), &store::load_presets()),
        _ => None,
    };
    next.map_or(Change::Wrong, Change::To)
}

fn show(settings: &Settings, status: &pipewire::Status) {
    let name = preset::matching(settings, &store::load_presets()).unwrap_or_else(|| gettext("own sound"));
    let state = match (status.node, status.enabled, &status.output) {
        (None, ..) => gettext("not loaded"),
        (_, false, _) => gettext("off, original sound"),
        (_, _, Output::Other(output)) => fill("waiting, sound goes to {}", output),
        _ => gettext("on"),
    };
    let eq = if settings.eq { "on" } else { "off" };
    println!(
        "Boomlet: {state} | {name} | kick {}  treble {}  bass {} | eq {eq}",
        settings.kick, settings.treble, settings.bass
    );
    if settings.eq && settings.gains != MUSIC_GAINS {
        let names = ["60", "150", "400", "1k", "2.4k", "15k"];
        let list: Vec<String> = names.iter().zip(settings.gains).map(|(n, g)| format!("{n} Hz {g:+.1}")).collect();
        println!("         {}", list.join("  "));
    }
}

fn list_presets(now: &Settings) {
    let own = store::load_presets();
    let active = preset::matching(now, &own);
    let names = BuiltIn::ALL.iter().map(|p| p.name().to_owned()).chain(own.iter().map(|p| p.name.clone()));
    for name in names {
        println!("{} {name}", if Some(&name) == active.as_ref() { "*" } else { " " });
    }
}

fn work(words: &[&str]) -> Result<ExitCode, Error> {
    let now = store::load().unwrap_or_default();
    match *words {
        ["preset"] => {
            list_presets(&now);
            return Ok(ExitCode::SUCCESS);
        }
        ["status"] => {
            show(&now, &pipewire::status()?);
            return Ok(ExitCode::SUCCESS);
        }
        [switch @ ("on" | "off")] => {
            let node = pipewire::status()?.node.ok_or(Error::NotLoaded)?;
            pipewire::set_enabled(node, switch == "on")?;
            show(&now, &pipewire::status()?);
            return Ok(ExitCode::SUCCESS);
        }
        _ => {}
    }
    let Change::To(next) = change(now, words) else {
        if let ["preset", name @ ..] = words {
            eprintln!("{}", fill("There is no preset called {}. See them with: boomlet preset", &name.join(" ")));
        } else {
            eprintln!("{}", usage());
        }
        return Ok(ExitCode::from(2));
    };
    let status = pipewire::status();
    let here = status.as_ref().is_ok_and(|s| s.has_speaker);
    if !here && store::load().is_none() {
        return Err(status.err().unwrap_or(Error::OtherComputer));
    }
    // Saved first: even if the effect is not running now, the next login uses it.
    store::save(&next)?;
    let status = status?;
    pipewire::apply(&status, &next)?;
    show(&next, &status);
    Ok(ExitCode::SUCCESS)
}

pub fn run(words: &[String]) -> ExitCode {
    let words: Vec<&str> = words.iter().map(String::as_str).collect();
    match words[..] {
        ["-h" | "--help" | "help"] => println!("{}", usage()),
        ["-V" | "--version"] => println!("boomlet {}", env!("CARGO_PKG_VERSION")),
        _ => {
            return work(&words).unwrap_or_else(|error| {
                eprintln!("boomlet: {}", explain(&error));
                ExitCode::FAILURE
            })
        }
    }
    ExitCode::SUCCESS
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bands_answer_to_their_usual_names() {
        for (text, index) in [("60", 0), ("150Hz", 1), ("400", 2), ("1k", 3), ("2.4kHz", 4), ("15000", 5), ("56", 0)] {
            assert_eq!(band_index(text), Some(index), "{text}");
        }
        for text in ["", "bass", "-60", "5", "0", "NaN"] {
            assert_eq!(band_index(text), None, "{text}");
        }
    }

    #[test]
    fn words_become_settings() {
        let now = Settings { eq: false, ..Settings::default() };
        let get = |words: &[&str]| match change(now, words) {
            Change::To(s) => Some(s),
            Change::Wrong => None,
        };
        assert_eq!(get(&["reset"]), Some(Settings::default()));
        assert_eq!(get(&["kick", "9"]).unwrap().kick, 9);
        assert_eq!(get(&["band", "150", "3,5"]).unwrap().gains, [0.0, 3.5, 0.0, 0.0, 0.0, 0.0]);
        assert_eq!(get(&["preset", "PODCAST"]), Some(BuiltIn::Podcast.settings()));
        for wrong in [&["kick", "11"][..], &["kick", "-1"], &["eq", "x"], &["band", "150", "13"], &["sing"], &["kick"]]
        {
            assert_eq!(get(wrong), None, "{wrong:?}");
        }
    }
}
