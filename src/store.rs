//! Where settings live. The sound of each output is a line in its effect's own file, so there is one source of truth:
//! the file PipeWire loads at login. Saved presets are a separate list and never decide what plays.

use crate::chain::{build, build_outside, read_settings, Layout, SPEAKER};
use crate::device::{Device, Kind};
use crate::pipewire::Error;
use crate::preset::Preset;
use crate::settings::Settings;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::{env, fs, io};

fn config_home() -> PathBuf {
    match env::var_os("XDG_CONFIG_HOME").map(PathBuf::from) {
        Some(path) if path.is_absolute() => path,
        _ => PathBuf::from(env::var_os("HOME").unwrap_or_default()).join(".config"),
    }
}

/// The file PipeWire's filter-chain service loads for an output. The name of the laptop's dates from before the project
/// was called Boomlet.
pub fn effect_file(device: &Device) -> PathBuf {
    let name = if device.is_laptop() { "speaker-nendang".to_owned() } else { device.node() };
    config_home().join(format!("pipewire/filter-chain.conf.d/{name}.conf"))
}

pub fn presets_file() -> PathBuf {
    config_home().join("boomlet/presets.json")
}

fn failed(path: &Path) -> impl Fn(io::Error) -> Error + '_ {
    move |e| Error::File(format!("{}: {e}", path.display()))
}

/// Writes a file whole or not at all: a crash in the middle leaves the old one.
fn write_whole(path: &Path, text: &str) -> Result<(), Error> {
    let part = PathBuf::from(format!("{}.tmp", path.display()));
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder).map_err(failed(folder))?;
    }
    fs::write(&part, text).map_err(failed(&part))?;
    fs::rename(&part, path).map_err(failed(path))
}

/// The saved settings of an output, or `None` while its effect has not been set up.
pub fn load(device: &Device) -> Option<Settings> {
    let settings = read_settings(&fs::read_to_string(effect_file(device)).ok()?)?;
    // A file moved here from another output would bring filters that do not belong.
    ((settings.kind == Kind::Laptop) == device.is_laptop()).then_some(settings)
}

pub fn save(device: &Device, settings: &Settings) -> Result<(), Error> {
    let text =
        if device.is_laptop() { build(settings, Layout::Twin, SPEAKER, "") } else { build_outside(settings, device) };
    write_whole(&effect_file(device), &text)
}

/// Forgets an output: its effect is gone once the service has started again.
pub fn forget(device: &Device) -> Result<(), Error> {
    let path = effect_file(device);
    match fs::remove_file(&path) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(failed(&path)(error)),
        _ => Ok(()),
    }
}

/// Your own presets, in the order they were saved. A file that cannot be read counts as empty; it is kept aside when
/// the next preset is saved.
pub fn load_presets() -> Vec<Preset> {
    fs::read_to_string(presets_file()).ok().and_then(|text| parse_presets(&text)).unwrap_or_default()
}

fn parse_presets(text: &str) -> Option<Vec<Preset>> {
    let list = serde_json::from_str::<Value>(text).ok()?;
    let read = |entry: &Value| {
        let name = entry["name"].as_str()?.trim();
        let settings = Settings::from_json(&entry["settings"].to_string())?;
        (!name.is_empty()).then(|| Preset { name: name.to_owned(), settings })
    };
    Some(list["presets"].as_array()?.iter().filter_map(read).collect())
}

pub fn save_presets(presets: &[Preset]) -> Result<(), Error> {
    let path = presets_file();
    if fs::read_to_string(&path).is_ok_and(|text| parse_presets(&text).is_none()) {
        fs::rename(&path, path.with_extension("json.broken")).map_err(failed(&path))?;
    }
    let entry = |p: &Preset| {
        let s = p.settings;
        let mut settings = json!({"kick": s.kick, "treble": s.treble, "bass": s.bass, "eq": s.eq, "bands": s.gains});
        if s.kind != Kind::Laptop {
            settings["kind"] = s.kind.key().into();
            settings["space"] = s.space.into();
        }
        json!({"name": p.name, "settings": settings})
    };
    let list = json!({"version": 1, "presets": presets.iter().map(entry).collect::<Vec<_>>()});
    write_whole(&path, &format!("{list:#}\n"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn presets_keep_what_can_be_read() {
        let text = r#"{"version": 1, "presets": [
            {"name": "Night", "settings": {"kick": 2, "treble": 3, "bass": 4, "eq": true, "bands": [0, 1, 2, 3, 4, 5]}},
            {"name": "  ", "settings": {"kick": 1}}, {"settings": {}}, 5, {"name": "Odd", "settings": 3}]}"#;
        let list = parse_presets(text).unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!((list[0].name.as_str(), list[0].settings.gains[5]), ("Night", 5.0));
        assert!(parse_presets("[]").is_none());
        assert!(parse_presets("{").is_none());
    }
}
