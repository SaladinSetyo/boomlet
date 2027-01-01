//! Talks to PipeWire through its own command line tools, which every system that runs the effect already has.

use crate::device::{Device, Kind};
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
    /// A Bluetooth device did not take this codec.
    Codec(String),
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
            Self::Codec(name) => write!(f, "the device did not change to {name}"),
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

impl Effect {
    /// Whether an older Boomlet wrote the file this effect was started from, so that filters are missing that these
    /// settings need. The laptop's own chain has not changed since the first version.
    pub fn is_behind(&self, settings: &Settings) -> bool {
        settings.kind != Kind::Laptop
            && settings.level_controls().iter().any(|(name, _)| !self.controls.contains_key(name))
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Status {
    /// Where the desktop plays sound right now.
    pub output: Option<Device>,
    /// Every output that can play, that one included. What has a plug and is not plugged in is left out.
    pub outputs: Vec<Device>,
    pub volume: Volume,
    /// The Bluetooth codecs that output offers for music; empty for everything that is not Bluetooth.
    pub codecs: Vec<Codec>,
    /// The effect of that output; `None` while it is not loaded.
    pub effect: Option<Effect>,
    pub meter: Meter,
}

/// The volume of an output, as the desktop shows it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Volume {
    pub percent: u32,
    pub muted: bool,
}

/// A way to send music over Bluetooth.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Codec {
    pub name: String,
    pub active: bool,
    /// The number PipeWire knows it by.
    profile: u64,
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
    // A comma as the decimal sign would be misread.
    let out = Command::new(program)
        .args(args)
        .env("LC_ALL", "C.UTF-8")
        .output()
        .map_err(|e| Error::Tool(format!("{program}: {e}")))?;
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
fn read_devices(objects: &[Value]) -> impl Iterator<Item = (&Value, Device)> + '_ {
    let sinks = objects.iter().filter(|o| {
        let props = &o["info"]["props"];
        props["media.class"] == "Audio/Sink" && props["filter.smart"].is_null()
    });
    sinks.filter_map(|sink| {
        let card = card_of(objects, sink).map(|card| &card["info"]["props"]);
        Some((sink, Device::read(&sink["info"]["props"], card)?))
    })
}

/// The sound card or Bluetooth device an output belongs to.
fn card_of<'a>(objects: &'a [Value], sink: &Value) -> Option<&'a Value> {
    objects.iter().find(|o| !o["id"].is_null() && o["id"] == sink["info"]["props"]["device.id"])
}

fn list(value: &Value) -> &[Value] {
    value.as_array().map(Vec::as_slice).unwrap_or_default()
}

/// Whether something is plugged in, as far as the card can tell. Most outputs cannot tell, and count as there.
fn is_plugged_in(sink: &Value, card: Option<&Value>) -> bool {
    let Some(params) = card.map(|card| &card["info"]["params"]) else { return true };
    let port = &sink["info"]["props"]["card.profile.device"];
    let profile = &params["Profile"][0]["index"];
    let mut routes = list(&params["EnumRoute"]).iter().filter(|route| {
        let has = |key: &str, value: &Value| list(&route[key]).contains(value);
        route["direction"] == "Output" && has("devices", port) && has("profiles", profile)
    });
    let Some(first) = routes.next() else { return true };
    first["available"] != "no" || routes.any(|route| route["available"] != "no")
}

/// PipeWire keeps the volume as a factor for the signal; the desktop shows its cube root, which is closer to how loud it
/// seems.
fn read_volume(sink: &Value) -> Volume {
    let found = list(&sink["info"]["params"]["Props"]).iter().find(|group| group["channelVolumes"].is_array());
    let Some(props) = found else { return Volume::default() };
    let loudest = list(&props["channelVolumes"]).iter().filter_map(Value::as_f64).fold(0.0, f64::max);
    Volume { percent: (loudest.cbrt() * 100.0).round() as u32, muted: props["mute"] == true }
}

/// A Bluetooth device has a profile for each codec. Those for calls are left out: PipeWire picks one by itself while the
/// microphone is used.
fn read_codecs(card: Option<&Value>) -> Vec<Codec> {
    let Some(card) = card.filter(|card| card["info"]["props"]["device.api"] == "bluez5") else { return Vec::new() };
    let params = &card["info"]["params"];
    let now = params["Profile"][0]["index"].as_u64();
    let read = |profile: &Value| {
        let wanted = profile["name"].as_str()?.starts_with("a2dp-sink") && profile["available"] != "no";
        let (_, name) = profile["description"].as_str()?.rsplit_once("codec ").filter(|_| wanted)?;
        let index = profile["index"].as_u64()?;
        Some(Codec { name: name.trim_end_matches(')').to_owned(), active: Some(index) == now, profile: index })
    };
    list(&params["EnumProfile"]).iter().filter_map(read).collect()
}

fn read_status(dump: &Value) -> Status {
    let objects = objects(dump);
    let default = metadata(objects, "default").iter().find(|e| e["key"] == "default.audio.sink");
    let devices: Vec<(&Value, Device)> = read_devices(objects).collect();
    let playing = default.and_then(|e| e["value"]["name"].as_str()).and_then(|name| {
        // Someone may pick an effect itself as the output; it plays on the output it belongs to.
        devices.iter().find(|(_, d)| d.sink == name || format!("{}.input", d.node()) == name)
    });
    let meter = node(objects, &meter_name()).and_then(|o| o["id"].as_u64()).zip(playing);
    let meter = meter.map_or_else(Meter::default, |(meter, (sink, _))| {
        let links: Vec<&Value> =
            objects.iter().filter(|o| o["info"]["input-node-id"].as_u64() == Some(meter)).collect();
        let (right, wrong): (Vec<&Value>, Vec<&Value>) =
            links.into_iter().partition(|o| o["info"]["output-node-id"] == sink["id"]);
        Meter { cut_off: right.is_empty(), stale: wrong.iter().filter_map(|o| o["id"].as_u64()).collect() }
    });
    let output = playing.map(|(_, device)| device.clone());
    let there = |(sink, device): &&(&Value, Device)| {
        output.as_ref() == Some(device) || is_plugged_in(sink, card_of(objects, sink))
    };
    let mut outputs: Vec<Device> = devices.iter().filter(there).map(|(_, device)| device.clone()).collect();
    // The laptop's own speaker first, then by name: the order PipeWire has changes whenever something is connected.
    outputs.sort_by_key(|d| (!d.is_laptop(), d.label.to_lowercase(), d.sink.clone()));
    Status {
        effect: output.as_ref().and_then(|device| read_effect(objects, device)),
        volume: playing.map(|(sink, _)| read_volume(sink)).unwrap_or_default(),
        codecs: playing.map(|(sink, _)| read_codecs(card_of(objects, sink))).unwrap_or_default(),
        output,
        outputs,
        meter,
    }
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

/// The outputs come and go, and PipeWire gives their numbers to others. So each of these asks for the number first.
fn with_sink(device: &Device, act: impl FnOnce(&[Value], &Value, &str) -> Result<(), Error>) -> Result<(), Error> {
    let dump = dump()?;
    let sink = node(objects(&dump), &device.sink).ok_or(Error::NoOutput)?;
    act(objects(&dump), sink, &sink["id"].to_string())
}

/// Sends the sound of every app to this output, as the sound settings do.
pub fn choose(device: &Device) -> Result<(), Error> {
    with_sink(device, |_, _, id| run("wpctl", &["set-default", id]).map(|_| ()))
}

/// Sets the volume; a muted output is heard again.
pub fn set_volume(device: &Device, percent: u32) -> Result<(), Error> {
    with_sink(device, |_, sink, id| {
        run("wpctl", &["set-volume", id, &format!("{}%", percent.min(100))])?;
        if read_volume(sink).muted {
            run("wpctl", &["set-mute", id, "0"])?;
        }
        Ok(())
    })
}

pub fn set_muted(device: &Device, muted: bool) -> Result<(), Error> {
    with_sink(device, |_, _, id| run("wpctl", &["set-mute", id, if muted { "1" } else { "0" }]).map(|_| ()))
}

/// Changes the Bluetooth codec, and waits until the output is back: it goes away for a moment. PipeWire remembers the
/// choice for this device.
pub fn set_codec(device: &Device, name: &str) -> Result<(), Error> {
    with_sink(device, |objects, sink, _| {
        let card = card_of(objects, sink).ok_or(Error::NoOutput)?;
        let codecs = read_codecs(Some(card));
        let codec = codecs.iter().find(|codec| codec.name == name).ok_or(Error::NoOutput)?;
        let profile = format!("{{ index: {}, save: true }}", codec.profile);
        run("pw-cli", &["s", &card["id"].to_string(), "Profile", &profile]).map(|_| ())
    })?;
    // Real headphones take five to seven seconds.
    for _ in 0..60 {
        thread::sleep(Duration::from_millis(200));
        let is_back = |status: Status| {
            let here = status.output.is_some_and(|output| output.sink == device.sink);
            here && status.codecs.iter().any(|codec| codec.active && codec.name == name)
        };
        if status().is_ok_and(is_back) {
            return Ok(());
        }
    }
    Err(Error::Codec(name.to_owned()))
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

    /// The shape of what PipeWire says about a laptop with a jack that is empty and a Bluetooth headset.
    #[test]
    fn reads_what_can_be_chosen() {
        let route = |name: &str, port: u64, available: &str| json!({"direction": "Output", "name": name, "devices": [port], "profiles": [1], "available": available});
        let sink = |id: u64, name: &str, card: u64, port: u64, volume: f64, mute: bool| {
            json!({"id": id, "info": {
                "props": {"node.name": name, "node.description": name, "media.class": "Audio/Sink", "device.id": card,
                    "card.profile.device": port},
                "params": {"Props": [{"volume": 1.0, "mute": mute, "channelVolumes": [volume, volume]}, {"params": []}]}}})
        };
        let codec = |index: u64, name: &str, text: &str| json!({"index": index, "name": name, "description": text, "available": "yes"});
        let mut dump = json!([
            {"id": 62, "info": {"props": {"device.api": "alsa"}, "params": {"Profile": [{"index": 1}],
                "EnumRoute": [route("speaker", 0, "unknown"), route("jack", 1, "no"), route("hdmi", 2, "no")]}}},
            {"id": 109, "info": {"props": {"device.api": "bluez5", "device.form-factor": "headphone"}, "params": {
                "Profile": [{"index": 131074}],
                "EnumRoute": [{"direction": "Output", "devices": [1], "profiles": [131073, 131074], "available": "yes"}],
                "EnumProfile": [codec(0, "off", "Off"),
                    codec(131073, "a2dp-sink", "High Fidelity Playback (A2DP Sink, codec SBC)"),
                    codec(131074, "a2dp-sink-sbc_xq", "High Fidelity Playback (A2DP Sink, codec SBC-XQ)"),
                    codec(196864, "headset-head-unit-cvsd", "Headset Head Unit (HSP/HFP, codec CVSD)")]}}},
            sink(39, SPEAKER, 62, 0, 0.238305, false), sink(38, "jack", 62, 1, 1.0, false),
            sink(37, "hdmi", 62, 2, 1.0, false), sink(125, "bluez_output.AA.1", 109, 1, 0.249962, true),
            {"id": 7, "props": {"metadata.name": "default"},
             "metadata": [{"subject": 0, "key": "default.audio.sink", "value": {"name": "bluez_output.AA.1"}}]},
        ]);
        let status = read_status(&dump);
        let names: Vec<&str> = status.outputs.iter().map(|d| d.sink.as_str()).collect();
        assert_eq!(names, [SPEAKER, "bluez_output.AA.1"]);
        assert_eq!(status.volume, Volume { percent: 63, muted: true });
        let codecs: Vec<(&str, bool)> = status.codecs.iter().map(|c| (c.name.as_str(), c.active)).collect();
        assert_eq!(codecs, [("SBC", false), ("SBC-XQ", true)]);
        // An empty jack that is chosen all the same is shown: it is where the sound goes.
        dump[6]["metadata"][0]["value"]["name"] = json!("jack");
        let status = read_status(&dump);
        assert_eq!((status.outputs.len(), status.volume.percent, status.codecs.len()), (3, 100, 0));
        dump[0]["info"]["params"]["EnumRoute"][2]["available"] = json!("yes");
        assert_eq!(read_status(&dump).outputs.len(), 4);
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
    fn an_effect_without_the_newest_filters_is_behind() {
        let settings = |kind| Settings { kind, ..Settings::default() };
        let has =
            |kind| Effect { node: 1, enabled: true, controls: settings(kind).level_controls().into_iter().collect() };
        // Until 0.3.2 speakers had none of this, and until 0.4.0 headphones had none.
        for kind in [Kind::Headphones, Kind::Speakers] {
            let mut old = has(kind);
            old.controls.remove("deep:Add");
            assert!(old.is_behind(&settings(kind)));
        }
        assert!(!has(Kind::Speakers).is_behind(&settings(Kind::Speakers)));
        assert!(!has(Kind::Headphones).is_behind(&settings(Kind::Headphones)));
        assert!(!Effect { node: 1, enabled: true, controls: HashMap::new() }.is_behind(&settings(Kind::Laptop)));
    }

    #[test]
    fn an_empty_or_odd_dump_is_not_a_crash() {
        for odd in [json!([]), json!({}), json!([{"info": null}, 3])] {
            let status = read_status(&odd);
            assert_eq!((status.output, status.effect, status.meter), (None, None, Meter::default()));
            assert!(status.outputs.is_empty() && status.codecs.is_empty());
        }
    }
}
