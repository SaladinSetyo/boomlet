//! Talks to PipeWire through its own command line tools, which every system that runs the effect already has.

use crate::chain::{NODE, SPEAKER};
use crate::settings::{Path, Settings};
use serde_json::Value;
use std::collections::HashMap;
use std::process::Command;
use std::time::Duration;
use std::{fmt, thread};

#[derive(Debug)]
pub enum Error {
    /// The effect's nodes do not exist: the filter-chain service is stopped or has not read the file yet.
    NotLoaded,
    /// This computer does not have the speaker, and nothing has been set up on it.
    OtherComputer,
    /// A tool is missing, or it failed; what it said.
    Tool(String),
    /// A file could not be read or written.
    File(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Self::NotLoaded => write!(f, "the effect is not loaded"),
            Self::OtherComputer => write!(f, "this computer does not have the speaker"),
            Self::Tool(text) | Self::File(text) => write!(f, "{text}"),
        }
    }
}

impl std::error::Error for Error {}

/// Where the desktop plays sound right now.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Output {
    Speaker,
    /// Anything else, with the name the sound settings show.
    Other(String),
    Unknown,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Status {
    /// The effect's input node; `None` while it is not loaded.
    pub node: Option<u32>,
    pub enabled: bool,
    /// Whether this computer has the speaker the effect is made for.
    pub has_speaker: bool,
    pub output: Output,
    /// The wave's meter is there, but nothing leads to it. The speaker is a new one after WirePlumber restarts, and the
    /// links to the old one are gone.
    pub meter_cut_off: bool,
    /// The filter controls as they are now, as `node:Control` and value.
    pub controls: HashMap<String, f64>,
}

fn run(program: &str, args: &[&str]) -> Result<String, Error> {
    let out = Command::new(program).args(args).output().map_err(|e| Error::Tool(format!("{program}: {e}")))?;
    let said = String::from_utf8_lossy(&out.stderr).trim().to_owned();
    if !out.status.success() {
        return Err(Error::Tool(format!("{program}: {}", if said.is_empty() { out.status.to_string() } else { said })));
    }
    // pw-cli reports a wrong object on stderr or stdout but still ends well.
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    match said.lines().chain(text.lines()).find(|l| l.starts_with("Error:")) {
        Some(line) => Err(Error::Tool(format!("{program}: {line}"))),
        None => Ok(text),
    }
}

pub fn status() -> Result<Status, Error> {
    let dump: Value = serde_json::from_str(&run("pw-dump", &[])?).map_err(|e| Error::Tool(format!("pw-dump: {e}")))?;
    Ok(read_status(&dump))
}

fn read_status(dump: &Value) -> Status {
    let objects = dump.as_array().map(Vec::as_slice).unwrap_or_default();
    let node = |name: &str| objects.iter().find(|o| o["info"]["props"]["node.name"] == name);
    let entries = |name: &str| {
        let found = objects.iter().find(|o| o["props"]["metadata.name"] == name);
        found.and_then(|o| o["metadata"].as_array()).map(Vec::as_slice).unwrap_or_default()
    };
    let effect = node(&format!("{NODE}.input")).and_then(|o| o["id"].as_u64()).map(|id| id as u32);
    let disabled = entries("filters").iter().any(|e| {
        e["subject"].as_u64().map(|s| s as u32) == effect
            && e["key"] == "filter.smart.disabled"
            && (e["value"] == true || e["value"] == "true")
    });
    let default =
        entries("default").iter().find(|e| e["key"] == "default.audio.sink").and_then(|e| e["value"]["name"].as_str());
    let output = match default {
        Some(SPEAKER) => Output::Speaker,
        // Someone may pick the effect itself as the output; it plays on the speaker.
        Some(name) if name == format!("{NODE}.input") => Output::Speaker,
        Some(name) => {
            let label = node(name).and_then(|o| o["info"]["props"]["node.description"].as_str()).unwrap_or(name);
            Output::Other(label.to_owned())
        }
        None => Output::Unknown,
    };
    let id = |name: &str| node(name).and_then(|o| o["id"].as_u64());
    let has_speaker = node(SPEAKER).is_some();
    let meter_cut_off = has_speaker
        && id(&crate::spectrum::meter_name())
            .is_some_and(|meter| !objects.iter().any(|o| o["info"]["input-node-id"].as_u64() == Some(meter)));
    let controls = node(&format!("{NODE}.input")).map(read_controls).unwrap_or_default();
    Status { controls, node: effect, enabled: effect.is_some() && !disabled, has_speaker, meter_cut_off, output }
}

/// PipeWire lists the controls as name, value, name, value, in one of several groups of properties.
fn read_controls(node: &Value) -> HashMap<String, f64> {
    let groups = node["info"]["params"]["Props"].as_array().map(Vec::as_slice).unwrap_or_default();
    let lists = groups.iter().filter_map(|g| g["params"].as_array());
    lists.flat_map(|l| l.chunks_exact(2)).filter_map(|p| Some((p[0].as_str()?.to_owned(), p[1].as_f64()?))).collect()
}

/// Left and right travel in one message, so they never drift apart.
fn send(node: u32, controls: &[(String, f64)]) -> Result<(), Error> {
    let list: Vec<String> = controls.iter().map(|(name, value)| format!("\"{name}\" {value:?}")).collect();
    run("pw-cli", &["s", &node.to_string(), "Props", &format!("{{ params = [ {} ] }}", list.join(" "))]).map(|_| ())
}

/// How long the silent equalizer path gets to settle on new values before it is heard.
const SETTLE: Duration = Duration::from_millis(60);
const FADE_STEPS: i32 = 16;

/// Makes the running effect sound like `settings`, without a gap or a click.
pub fn apply(status: &Status, settings: &Settings) -> Result<(), Error> {
    let node = status.node.ok_or(Error::NotLoaded)?;
    let new = |list: Vec<(String, f64)>| -> Vec<(String, f64)> {
        let same = |name: &str, value: f64| status.controls.get(name).is_some_and(|now| (now - value).abs() < 1e-4);
        list.into_iter().filter(|(name, value)| !same(name, *value)).collect()
    };
    let levels = new(settings.level_controls());
    if !levels.is_empty() {
        send(node, &levels)?;
    }
    let Some(&first) = status.controls.get("swapL:Gain 1") else {
        // An effect written before the second path existed; it has one until the next login.
        let bands = new(settings.eq_controls(Path::A));
        return if bands.is_empty() { Ok(()) } else { send(node, &bands) };
    };
    let heard = if first >= 0.5 { Path::A } else { Path::B };
    let right = new(settings.eq_controls(heard)).is_empty();
    // A change that was cut off in the middle leaves both paths half open; then the fade is finished here.
    let settled = first == 0.0 || first == 1.0;
    if right && settled {
        return Ok(());
    }
    let next = if right { heard } else { heard.other() };
    let quiet = new(settings.eq_controls(next));
    if !quiet.is_empty() {
        send(node, &quiet)?;
        thread::sleep(SETTLE);
    }
    let goal = if next == Path::A { 1.0 } else { 0.0 };
    for step in 1..=FADE_STEPS {
        let part = f64::from(step) / f64::from(FADE_STEPS);
        let a = if step == FADE_STEPS { goal } else { first + (goal - first) * part };
        let fade = |c: char| [(format!("swap{c}:Gain 1"), a), (format!("swap{c}:Gain 2"), 1.0 - a)];
        send(node, &[fade('L'), fade('R')].concat())?;
    }
    Ok(())
}

/// Lets sound pass through the effect or around it. PipeWire forgets this at logout, so the effect is on again at the
/// next login.
pub fn set_enabled(node: u32, on: bool) -> Result<(), Error> {
    let value = if on { "false" } else { "true" };
    run("pw-metadata", &["-n", "filters", &node.to_string(), "filter.smart.disabled", value, "Spa:String:JSON"])
        .map(|_| ())
}

/// Loads the effect's file by restarting the user service that reads it. Sound pauses for a moment.
pub fn start_service() -> Result<(), Error> {
    run("systemctl", &["--user", "enable", "filter-chain.service"])?;
    run("systemctl", &["--user", "restart", "filter-chain.service"]).map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn dump(default: &str, disabled: Value) -> Value {
        json!([
            {"id": 40, "info": {"props": {"node.name": SPEAKER, "node.description": "Speaker"}}},
            {"id": 41, "info": {"props": {"node.name": "phones", "node.description": "Headphones"}}},
            {"id": 55, "info": {"props": {"node.name": "speaker_nendang.input"}}},
            {"id": 7, "props": {"metadata.name": "default"},
             "metadata": [{"subject": 0, "key": "default.audio.sink", "value": {"name": default}}]},
            {"id": 8, "props": {"metadata.name": "filters"},
             "metadata": [{"subject": 12, "key": "filter.smart.disabled", "value": true},
                          {"subject": 55, "key": "filter.smart.disabled", "value": disabled}]},
        ])
    }

    #[test]
    fn reads_the_speaker_and_the_switch() {
        let s = read_status(&dump(SPEAKER, json!(false)));
        assert_eq!((s.node, s.enabled, s.has_speaker, s.output), (Some(55), true, true, Output::Speaker));
        assert!(!read_status(&dump(SPEAKER, json!(true))).enabled);
    }

    #[test]
    fn notices_a_meter_that_lost_its_links() {
        let mut dump = dump(SPEAKER, json!(false));
        assert!(!read_status(&dump).meter_cut_off);
        let objects = dump.as_array_mut().unwrap();
        objects.push(json!({"id": 70, "info": {"props": {"node.name": crate::spectrum::meter_name()}}}));
        assert!(read_status(&dump).meter_cut_off);
        dump.as_array_mut().unwrap().push(json!({"id": 71, "info": {"output-node-id": 40, "input-node-id": 70}}));
        assert!(!read_status(&dump).meter_cut_off);
    }

    #[test]
    fn reads_controls_from_the_group_that_has_them() {
        let props = json!([{"volume": 1.0}, {"params": ["eq1L:Gain", 6.7, "swapL:Gain 1", 1, "odd"]}]);
        let node = json!({"info": {"params": {"Props": props}}});
        assert_eq!(
            read_controls(&node),
            HashMap::from([("eq1L:Gain".to_owned(), 6.7), ("swapL:Gain 1".to_owned(), 1.0)])
        );
    }

    #[test]
    fn names_another_output() {
        assert_eq!(read_status(&dump("phones", json!(false))).output, Output::Other("Headphones".into()));
        assert_eq!(read_status(&dump("speaker_nendang.input", json!(false))).output, Output::Speaker);
    }

    #[test]
    fn an_empty_or_odd_dump_is_not_a_crash() {
        for odd in [json!([]), json!({}), json!([{"info": null}, 3])] {
            let s = read_status(&odd);
            assert_eq!((s.node, s.enabled, s.has_speaker, s.output), (None, false, false, Output::Unknown));
        }
    }
}
