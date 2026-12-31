//! Talks to PipeWire through its own command line tools, which every system that runs the effect already has.

use crate::device::Device;
use crate::settings::{Path, Settings};
use crate::spectrum::meter_name;
use serde_json::Value;
use std::collections::HashMap;
use std::process::Command;
use std::time::Duration;
use std::{fmt, thread};

#[derive(Debug)]
pub enum Error {
    /// The effect's nodes do not exist: the filter-chain service is stopped or has not read the file yet.
    NotLoaded,
    /// There is nothing to play sound on.
    NoOutput,
    /// Boomlet has not been set up for this output, which has this name.
    NotSetUp(String),
    /// A tool is missing, or it failed; what it said.
    Tool(String),
    /// A file could not be read or written.
    File(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Self::NotLoaded => write!(f, "the effect is not loaded"),
            Self::NoOutput => write!(f, "there is no sound output"),
            Self::NotSetUp(name) => write!(f, "Boomlet is not set up for {name}"),
            Self::Tool(text) | Self::File(text) => write!(f, "{text}"),
        }
    }
}

impl std::error::Error for Error {}

/// The filters of one output, while they are loaded.
#[derive(Clone, Debug, PartialEq)]
pub struct Effect {
    /// Its input node.
    pub node: u32,
    pub enabled: bool,
    /// The filter controls as they are now, as `node:Control` and value.
    pub controls: HashMap<String, f64>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Status {
    /// Where the desktop plays sound right now.
    pub output: Option<Device>,
    /// The effect of that output; `None` while it is not loaded.
    pub effect: Option<Effect>,
    pub meter: Meter,
}

/// How the wave's meter is linked. An output that comes back is a new one, and the links to the old one are gone.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Meter {
    /// The meter is there, but nothing leads to it from the output that plays.
    pub cut_off: bool,
    /// Links that still come from another output.
    pub stale: Vec<u64>,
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

/// Everything PipeWire knows.
fn dump() -> Result<Value, Error> {
    serde_json::from_str(&run("pw-dump", &[])?).map_err(|e| Error::Tool(format!("pw-dump: {e}")))
}

/// What plays now, and its effect.
pub fn status() -> Result<Status, Error> {
    Ok(read_status(&dump()?))
}

/// The effect of an output, whether or not it plays now.
pub fn effect(device: &Device) -> Result<Effect, Error> {
    read_effect(objects(&dump()?), device).ok_or(Error::NotLoaded)
}

fn objects(dump: &Value) -> &[Value] {
    dump.as_array().map(Vec::as_slice).unwrap_or_default()
}

fn node<'a>(objects: &'a [Value], name: &str) -> Option<&'a Value> {
    objects.iter().find(|o| o["info"]["props"]["node.name"] == name)
}

fn metadata<'a>(objects: &'a [Value], name: &str) -> &'a [Value] {
    let found = objects.iter().find(|o| o["props"]["metadata.name"] == name);
    found.and_then(|o| o["metadata"].as_array()).map(Vec::as_slice).unwrap_or_default()
}

fn read_effect(objects: &[Value], device: &Device) -> Option<Effect> {
    let input = node(objects, &format!("{}.input", device.node()))?;
    let id = input["id"].as_u64()?;
    let disabled = metadata(objects, "filters").iter().any(|e| {
        e["subject"].as_u64() == Some(id)
            && e["key"] == "filter.smart.disabled"
            && (e["value"] == true || e["value"] == "true")
    });
    Some(Effect { node: id as u32, enabled: !disabled, controls: read_controls(input) })
}

/// Every output that is not itself an effect of ours.
fn read_devices(objects: &[Value]) -> impl Iterator<Item = (u64, Device)> + '_ {
    let sinks = objects.iter().filter(|o| {
        let props = &o["info"]["props"];
        props["media.class"] == "Audio/Sink" && props["filter.smart"].is_null()
    });
    sinks.filter_map(|sink| {
        let props = &sink["info"]["props"];
        let card = objects.iter().find(|o| !o["id"].is_null() && o["id"] == props["device.id"]);
        Some((sink["id"].as_u64()?, Device::read(props, card.map(|c| &c["info"]["props"]))?))
    })
}

fn read_status(dump: &Value) -> Status {
    let objects = objects(dump);
    let default = metadata(objects, "default").iter().find(|e| e["key"] == "default.audio.sink");
    let playing = default.and_then(|e| e["value"]["name"].as_str()).and_then(|name| {
        // Someone may pick an effect itself as the output; it plays on the output it belongs to.
        read_devices(objects).find(|(_, d)| d.sink == name || format!("{}.input", d.node()) == name)
    });
    let meter = node(objects, &meter_name()).and_then(|o| o["id"].as_u64()).zip(playing.as_ref());
    let meter = meter.map_or_else(Meter::default, |(meter, (sink, _))| {
        let links: Vec<&Value> =
            objects.iter().filter(|o| o["info"]["input-node-id"].as_u64() == Some(meter)).collect();
        let (right, wrong): (Vec<&Value>, Vec<&Value>) =
            links.into_iter().partition(|o| o["info"]["output-node-id"].as_u64() == Some(*sink));
        Meter { cut_off: right.is_empty(), stale: wrong.iter().filter_map(|o| o["id"].as_u64()).collect() }
    });
    let output = playing.map(|(_, device)| device);
    Status { effect: output.as_ref().and_then(|device| read_effect(objects, device)), output, meter }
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
pub fn apply(effect: &Effect, settings: &Settings) -> Result<(), Error> {
    let new = |list: Vec<(String, f64)>| -> Vec<(String, f64)> {
        let same = |name: &str, value: f64| effect.controls.get(name).is_some_and(|now| (now - value).abs() < 1e-4);
        list.into_iter().filter(|(name, value)| !same(name, *value)).collect()
    };
    let now = |name: &str| effect.controls.get(name).copied();
    // How far the second path is open, and whether that takes steps or goes by itself.
    let (second, glides) = match (now("pick:Add"), now("swapL:Gain 1")) {
        (Some(pick), _) => (pick, true),
        (None, Some(first)) => (1.0 - first, false),
        (None, None) => {
            // An effect written before the second path existed; it has one until the next login.
            let all = new([settings.level_controls(), settings.eq_controls(Path::A)].concat());
            return if all.is_empty() { Ok(()) } else { send(effect.node, &all) };
        }
    };
    let heard = if second <= 0.5 { Path::A } else { Path::B };
    let next = if new(settings.eq_controls(heard)).is_empty() { heard } else { heard.other() };
    let quiet = new(settings.eq_controls(next));
    let levels = new(settings.level_controls());
    // A change that was cut off in the middle leaves both paths half open; then this is not empty, and it is finished.
    let goal = settings.path_controls(next);
    let steps = if new(goal.clone()).is_empty() { 0 } else { FADE_STEPS };
    if !glides && !levels.is_empty() {
        send(effect.node, &levels)?;
    }
    if !quiet.is_empty() {
        send(effect.node, &quiet)?;
        thread::sleep(SETTLE);
    }
    if glides {
        let all = [levels, new(goal)].concat();
        return if all.is_empty() { Ok(()) } else { send(effect.node, &all) };
    }
    for step in 1..=steps {
        let part = f64::from(step) / f64::from(FADE_STEPS);
        let at = |(name, goal): &(String, f64)| {
            let from = now(name).unwrap_or(*goal);
            (name.clone(), if step == FADE_STEPS { *goal } else { from + (goal - from) * part })
        };
        send(effect.node, &goal.iter().map(at).collect::<Vec<_>>())?;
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

/// Loads the files of all effects by restarting the user service that reads them. Sound pauses for a moment. An effect
/// that was off stays off.
pub fn start_service() -> Result<(), Error> {
    let off = dump().map(|dump| switched_off(objects(&dump))).unwrap_or_default();
    run("systemctl", &["--user", "enable", "filter-chain.service"])?;
    run("systemctl", &["--user", "restart", "filter-chain.service"])?;
    for name in off {
        // It takes a moment until the new one is there; one whose file is gone never comes back.
        for _ in 0..20 {
            thread::sleep(Duration::from_millis(100));
            let id = dump().ok().and_then(|dump| node(objects(&dump), &name)?["id"].as_u64());
            if let Some(id) = id {
                set_enabled(id as u32, false)?;
                break;
            }
        }
    }
    Ok(())
}

/// The names of our effects that sound goes around.
fn switched_off(objects: &[Value]) -> Vec<String> {
    let all = read_devices(objects).filter(|(_, d)| read_effect(objects, d).is_some_and(|e| !e.enabled));
    all.map(|(_, d)| format!("{}.input", d.node())).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chain::SPEAKER;
    use crate::device::Kind;
    use serde_json::json;

    fn dump(default: &str, disabled: Value) -> Value {
        json!([
            {"id": 30, "info": {"props": {"device.name": "bluez_card.AA", "device.form-factor": "headset"}}},
            {"id": 40, "info": {"props": {"node.name": SPEAKER, "node.description": "S", "media.class": "Audio/Sink"}}},
            {"id": 41, "info": {"props": {"node.name": "bluez_output.AA.1", "node.description": "Pods", "device.id": 30,
                "media.class": "Audio/Sink"}}},
            {"id": 55, "info": {"props": {"node.name": "speaker_nendang.input", "media.class": "Audio/Sink",
                "filter.smart": true}}},
            {"id": 7, "props": {"metadata.name": "default"},
             "metadata": [{"subject": 0, "key": "default.audio.sink", "value": {"name": default}}]},
            {"id": 8, "props": {"metadata.name": "filters"},
             "metadata": [{"subject": 12, "key": "filter.smart.disabled", "value": true},
                          {"subject": 55, "key": "filter.smart.disabled", "value": disabled}]},
        ])
    }

    #[test]
    fn reads_the_speaker_and_the_switch() {
        let on = read_status(&dump(SPEAKER, json!(false)));
        assert_eq!(on.output, Some(Device::laptop()));
        assert_eq!(on.effect.map(|e| (e.node, e.enabled)), Some((55, true)));
        let off = dump(SPEAKER, json!(true));
        assert!(!read_status(&off).effect.unwrap().enabled);
        assert_eq!(switched_off(objects(&off)), ["speaker_nendang.input"]);
    }

    #[test]
    fn follows_the_sound_to_another_output() {
        let mut dump = dump("bluez_output.AA.1", json!(false));
        let status = read_status(&dump);
        let pods = status.output.unwrap();
        assert_eq!((pods.label.as_str(), pods.kind), ("Pods", Kind::Headphones));
        assert_eq!(status.effect, None);
        let input = format!("{}.input", pods.node());
        let effect = json!({"id": 60, "info": {"props": {"node.name": input, "media.class": "Audio/Sink",
            "filter.smart": true}}});
        dump.as_array_mut().unwrap().push(effect);
        assert_eq!(read_status(&dump).effect.map(|e| (e.node, e.enabled)), Some((60, true)));
    }

    #[test]
    fn an_effect_picked_as_the_output_is_its_speaker() {
        assert_eq!(read_status(&dump("speaker_nendang.input", json!(false))).output, Some(Device::laptop()));
        assert_eq!(read_status(&dump("auto_null", json!(false))).output, None);
    }

    #[test]
    fn notices_a_meter_that_listens_to_nothing_or_to_the_wrong_output() {
        let mut dump = dump(SPEAKER, json!(false));
        assert_eq!(read_status(&dump).meter, Meter::default());
        let mut add = |object: Value| {
            dump.as_array_mut().unwrap().push(object);
            read_status(&dump).meter
        };
        let meter = add(json!({"id": 70, "info": {"props": {"node.name": meter_name()}}}));
        assert_eq!(meter, Meter { cut_off: true, stale: vec![] });
        let meter = add(json!({"id": 71, "info": {"output-node-id": 41, "input-node-id": 70}}));
        assert_eq!(meter, Meter { cut_off: true, stale: vec![71] });
        let meter = add(json!({"id": 72, "info": {"output-node-id": 40, "input-node-id": 70}}));
        assert_eq!(meter, Meter { cut_off: false, stale: vec![71] });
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
    fn an_empty_or_odd_dump_is_not_a_crash() {
        for odd in [json!([]), json!({}), json!([{"info": null}, 3])] {
            assert_eq!(read_status(&odd), Status { output: None, effect: None, meter: Meter::default() });
        }
    }
}
