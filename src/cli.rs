//! The terminal command. It uses the same engine and the same settings file as the window.

use crate::i18n::{device_name, fill, gettext};
use boomlet::device::{Device, Kind};
use boomlet::pipewire::{self, Error, Status};
use boomlet::preset::{self, BuiltIn};
use boomlet::settings::{tidy_gain, Settings, BANDS, GAIN_LIMIT, LEVEL_MAX};
use boomlet::store;
use std::io::Write;
use std::process::ExitCode;
use std::time::Duration;

/// Like `println!`, but content when nobody listens any more, as in `boomlet status | head -1`.
macro_rules! say {
    ($($text:tt)*) => {{
        let _ = writeln!(std::io::stdout(), $($text)*);
    }};
}

fn usage() -> String {
    gettext(
        "Boomlet: speaker tuning for the MSI Prestige 16 AI+, and an equalizer for what you connect to it.
Every command is about the output that plays now.

boomlet                     open the window
boomlet status              show what is active
boomlet on | off            use the effect, or hear the original sound (on again at every login)
boomlet preset              list the presets
boomlet preset NAME         switch to a preset
boomlet kick 0-10           how hard kicks hit
boomlet treble 0-10         how clear the treble is
boomlet bass 0-10           how full the bass is
boomlet space 0-10          how wide the sound is (not on the laptop speaker)
boomlet band HZ DB          move one equalizer band: 60, 150, 400, 1000, 2400 or 15000 Hz, -12 to 12 dB
boomlet eq on | off         use the six equalizer bands, or leave them flat
boomlet reset               go back to where this output started: Music on the laptop speaker, Flat elsewhere
boomlet output [NAME]       list the outputs, or play on another one
boomlet volume [0-100]      show or set the volume; also: mute, unmute
boomlet codec [NAME]        list the Bluetooth codecs, or change to one; sound pauses for a moment
boomlet setup               start shaping a new output; sound pauses for a moment
boomlet remove              stop shaping this output and forget its settings
boomlet --version           show the version",
    )
}

/// What went wrong, in the reader's language, with what to do about it.
pub fn explain(error: &Error) -> String {
    match error {
        Error::NotLoaded => gettext("The effect is not loaded. Start it with: systemctl --user restart filter-chain"),
        Error::NoOutput => gettext("There is nothing to play sound on."),
        Error::Codec(name) => fill("The device did not change to {}.", name),
        Error::NotSetUp(name) => fill("Boomlet does not shape {} yet. Set it up with: boomlet setup", name),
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
        ["reset"] => Some(Settings::start(now.kind)),
        ["kick", v] => level(v).map(|kick| Settings { kick, ..now }),
        ["treble", v] => level(v).map(|treble| Settings { treble, ..now }),
        ["bass", v] => level(v).map(|bass| Settings { bass, ..now }),
        ["space", v] if now.kind != Kind::Laptop => level(v).map(|space| Settings { space, ..now }),
        ["eq", v @ ("on" | "off")] => Some(Settings { eq: v == "on", ..now }),
        ["band", hz, db] => band_index(hz).and_then(|i| {
            let db = db.replace(',', ".").parse::<f64>().ok().filter(|db| db.abs() <= GAIN_LIMIT)?;
            let mut gains = now.heard_gains();
            gains[i] = tidy_gain(db);
            Some(Settings { eq: true, gains, ..now })
        }),
        ["preset", ref name @ ..] if !name.is_empty() => {
            preset::find(&name.join(" "), now.kind, &store::load_presets())
        }
        _ => None,
    };
    next.map_or(Change::Wrong, Change::To)
}

fn show(device: &Device, settings: &Settings, status: &Status) {
    let name = preset::matching(settings, &store::load_presets()).unwrap_or_else(|| gettext("own sound"));
    let state = match &status.effect {
        None if store::load(device).is_none() => gettext("not set up"),
        None => gettext("not loaded"),
        Some(effect) if !effect.enabled => gettext("off, original sound"),
        Some(_) => gettext("on"),
    };
    let eq = if settings.eq { "on" } else { "off" };
    let mut line = format!("Boomlet: {state} | ");
    if !device.is_laptop() {
        line += &format!("{} | ", device_name(device));
    }
    line += &format!("{name} | kick {}  treble {}  bass {}", settings.kick, settings.treble, settings.bass);
    if !device.is_laptop() {
        line += &format!("  space {}", settings.space);
    }
    say!("{line} | eq {eq}");
    if settings.eq && settings.gains != Settings::start(settings.kind).gains {
        let names = ["60", "150", "400", "1k", "2.4k", "15k"];
        let list: Vec<String> = names.iter().zip(settings.gains).map(|(n, g)| format!("{n} Hz {g:+.1}")).collect();
        say!("         {}", list.join("  "));
    }
}

fn list_presets(now: &Settings) {
    let own = store::load_presets();
    let active = preset::matching(now, &own);
    let saved = preset::usable(&own, now.kind).map(|p| p.name.clone());
    let names = BuiltIn::ALL.iter().map(|p| p.name().to_owned()).chain(saved);
    for name in names {
        say!("{} {name}", if Some(&name) == active.as_ref() { "*" } else { " " });
    }
}

/// The output that plays. While PipeWire does not say, it is the laptop's speaker, if that has been set up.
fn target(status: &Result<Status, Error>) -> Option<Device> {
    let playing = status.as_ref().ok().and_then(|s| s.output.clone());
    playing.or_else(|| store::load(&Device::laptop()).map(|_| Device::laptop()))
}

/// The one of `names` that `text` means: its whole name, or a beginning that only it has.
fn pick<'a>(text: &str, names: &'a [String]) -> Option<&'a String> {
    let text = text.trim().to_lowercase();
    let whole = names.iter().find(|name| name.to_lowercase() == text);
    let mut starts = names.iter().filter(|name| name.to_lowercase().starts_with(&text));
    whole.or_else(|| starts.next().filter(|_| starts.next().is_none() && !text.is_empty()))
}

/// Shows a list with a star at what is in use.
fn list(names: &[String], active: Option<&String>) {
    for name in names {
        say!("{} {name}", if Some(name) == active { "*" } else { " " });
    }
}

/// The commands about the output itself, not its sound. `None` when `words` are not one of them.
fn work_on_output(words: &[&str], status: &Status) -> Option<Result<ExitCode, Error>> {
    let output = status.output.as_ref();
    let outputs: Vec<String> = status.outputs.iter().map(device_name).collect();
    let codecs: Vec<String> = status.codecs.iter().map(|c| c.name.clone()).collect();
    let unknown = |text: String| {
        eprintln!("{text}");
        Ok(ExitCode::from(2))
    };
    let done = |result: Result<(), Error>| result.map(|()| ExitCode::SUCCESS);
    Some(match *words {
        ["output"] => {
            list(&outputs, output.map(device_name).as_ref());
            Ok(ExitCode::SUCCESS)
        }
        ["output", ref name @ ..] => {
            let name = name.join(" ");
            match pick(&name, &outputs).and_then(|name| status.outputs.iter().find(|d| device_name(d) == *name)) {
                Some(device) => done(pipewire::choose(device)),
                None => unknown(fill("There is no output called {}. See them with: boomlet output", &name)),
            }
        }
        ["volume" | "codec", ..] if output.is_none() => Err(Error::NoOutput),
        ["volume"] => {
            let muted = if status.volume.muted { format!(" ({})", gettext("muted")) } else { String::new() };
            say!("{}%{muted}", status.volume.percent);
            Ok(ExitCode::SUCCESS)
        }
        ["volume", word @ ("mute" | "unmute")] => done(pipewire::set_muted(output?, word == "mute")),
        ["volume", text] => {
            let percent = text.trim_end_matches('%').parse::<u32>().ok().filter(|percent| *percent <= 100)?;
            done(pipewire::set_volume(output?, percent))
        }
        ["codec", ..] if codecs.is_empty() => {
            unknown(fill("{} is not connected with Bluetooth, so there is no codec.", &device_name(output?)))
        }
        ["codec"] => {
            list(&codecs, status.codecs.iter().find(|c| c.active).map(|c| &c.name));
            Ok(ExitCode::SUCCESS)
        }
        ["codec", name] => match pick(name, &codecs) {
            Some(codec) => done(pipewire::set_codec(output?, codec)),
            None => unknown(fill("There is no codec called {}. See them with: boomlet codec", name)),
        },
        _ => return None,
    })
}

/// Restarts the service that holds the effects, then tells how things are.
fn restart(device: &Device) -> Result<ExitCode, Error> {
    pipewire::start_service()?;
    std::thread::sleep(Duration::from_millis(800));
    show(device, &store::load(device).unwrap_or(Settings::start(device.kind)), &pipewire::status()?);
    Ok(ExitCode::SUCCESS)
}

fn work(words: &[&str]) -> Result<ExitCode, Error> {
    let status = pipewire::status();
    if let Some(done) = status.as_ref().ok().and_then(|status| work_on_output(words, status)) {
        return done;
    }
    if matches!(words, ["output" | "volume" | "codec", ..]) {
        // The words are right only if PipeWire is not there to answer them.
        status?;
        eprintln!("{}", usage());
        return Ok(ExitCode::from(2));
    }
    let Some(device) = target(&status) else { return Err(status.err().unwrap_or(Error::NoOutput)) };
    let known = store::load(&device);
    let now = known.unwrap_or(Settings::start(device.kind));
    match *words {
        ["preset"] => {
            list_presets(&now);
            return Ok(ExitCode::SUCCESS);
        }
        ["status"] => {
            show(&device, &now, &status?);
            return Ok(ExitCode::SUCCESS);
        }
        [switch @ ("on" | "off")] => {
            let Some(effect) = status?.effect else {
                let new = known.is_none() && !device.is_laptop();
                return Err(if new { Error::NotSetUp(device.label) } else { Error::NotLoaded });
            };
            pipewire::set_enabled(effect.node, switch == "on")?;
            show(&device, &now, &pipewire::status()?);
            return Ok(ExitCode::SUCCESS);
        }
        ["setup"] => {
            // Also when it is there already: the file may be from an older version.
            store::save(&device, &now)?;
            return restart(&device);
        }
        ["remove"] if !device.is_laptop() => {
            store::forget(&device)?;
            return restart(&device);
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
    if known.is_none() && !device.is_laptop() {
        return Err(Error::NotSetUp(device.label));
    }
    // Saved first: even if the effect is not running now, the next login uses it.
    store::save(&device, &next)?;
    let status = status?;
    let effect = status.effect.as_ref().ok_or(Error::NotLoaded)?;
    if effect.is_behind(&next) {
        return restart(&device);
    }
    pipewire::apply(effect, &next)?;
    show(&device, &next, &status);
    Ok(ExitCode::SUCCESS)
}

pub fn run(words: &[String]) -> ExitCode {
    let words: Vec<&str> = words.iter().map(String::as_str).collect();
    match words[..] {
        ["-h" | "--help" | "help"] => say!("{}", usage()),
        ["-V" | "--version"] => say!("boomlet {}", env!("CARGO_PKG_VERSION")),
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
    fn a_beginning_is_enough_when_only_one_has_it() {
        let names = ["SBC", "SBC-XQ", "AAC", "AirPods Pro"].map(str::to_owned);
        let pick = |text: &str| pick(text, &names).map(String::as_str);
        assert_eq!(pick("sbc"), Some("SBC"));
        assert_eq!(pick("sbc-"), Some("SBC-XQ"));
        assert_eq!(pick("air"), Some("AirPods Pro"));
        assert_eq!((pick("a"), pick(""), pick("ldac")), (None, None, None));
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
        assert_eq!(get(&["preset", "PODCAST"]), Some(BuiltIn::Podcast.settings(Kind::Laptop)));
        assert_eq!(get(&["space", "3"]), None);
        let phones = Settings::start(Kind::Headphones);
        assert!(matches!(change(phones, &["space", "3"]), Change::To(s) if s.space == 3));
        assert!(matches!(change(Settings { kick: 4, ..phones }, &["reset"]), Change::To(s) if s == phones));
        for wrong in [&["kick", "11"][..], &["kick", "-1"], &["eq", "x"], &["band", "150", "13"], &["sing"], &["kick"]]
        {
            assert_eq!(get(wrong), None, "{wrong:?}");
        }
    }
}
