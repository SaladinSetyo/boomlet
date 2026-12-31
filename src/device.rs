//! What sound comes out of: the laptop's own speaker, or anything that is connected to it.

use crate::chain::{NODE, SPEAKER};
use serde_json::Value;

/// Each kind has its own filters, presets and starting point.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// The speaker of the MSI Prestige 16 AI+, with the filters made for it.
    Laptop,
    Headphones,
    Speakers,
}

impl Kind {
    pub fn key(self) -> &'static str {
        match self {
            Self::Laptop => "laptop",
            Self::Headphones => "headphones",
            Self::Speakers => "speakers",
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        [Self::Laptop, Self::Headphones, Self::Speakers].into_iter().find(|kind| kind.key() == key)
    }

    /// Presets are shared between headphones and speakers, never with the laptop's own speaker: what makes that one
    /// sound full would overwhelm anything else.
    pub fn shares_presets_with(self, other: Self) -> bool {
        (self == Self::Laptop) == (other == Self::Laptop)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Device {
    /// PipeWire's name for the output. It stays the same when the device comes back.
    pub sink: String,
    /// The name people know it by. Empty for the laptop's speaker, which the window names in the reader's language.
    pub label: String,
    pub kind: Kind,
}

impl Device {
    pub fn laptop() -> Self {
        Self { sink: SPEAKER.to_owned(), label: String::new(), kind: Kind::Laptop }
    }

    pub fn is_laptop(&self) -> bool {
        self.kind == Kind::Laptop
    }

    /// The start of the names of this device's effect in PipeWire, and of its file. It never holds the name of the
    /// output itself: other programs look for that name to find the real one.
    pub fn node(&self) -> String {
        if self.is_laptop() {
            return NODE.to_owned();
        }
        // FNV-1a: short, and the same in every version of Boomlet.
        let hash = self.sink.bytes().fold(0x811c_9dc5_u32, |h, b| (h ^ u32::from(b)).wrapping_mul(0x0100_0193));
        format!("boomlet_{hash:08x}")
    }

    /// Reads what PipeWire says about an output. `card` is the device the output belongs to.
    pub fn read(sink: &Value, card: Option<&Value>) -> Option<Self> {
        let text = |of: &Value, key: &str| of[key].as_str().unwrap_or_default().to_owned();
        let name = text(sink, "node.name");
        if name == SPEAKER {
            return Some(Self::laptop());
        }
        // PipeWire's stand-in while there is no output at all.
        if name.is_empty() || name == "auto_null" {
            return None;
        }
        // A sound card puts its own long name in front of every output; the profile has the short one.
        let short = text(sink, "device.profile.description");
        let long = text(sink, "node.description");
        let label = if sink["device.api"] == "alsa" && !short.is_empty() { short } else { long };
        let label = label.split_whitespace().collect::<Vec<_>>().join(" ");
        let mut signs = format!("{name} {label}");
        for of in [Some(sink), card].into_iter().flatten() {
            for key in ["device.form-factor", "device.form_factor", "device.icon-name", "device.icon_name"] {
                signs += &format!(" {}", text(of, key));
            }
        }
        let signs = signs.to_lowercase();
        let worn = ["headphone", "headset", "earbud", "earphone", "airpods", "buds", "hands-free"];
        let kind = if worn.iter().any(|sign| signs.contains(sign)) { Kind::Headphones } else { Kind::Speakers };
        Some(Self { label: if label.is_empty() { name.clone() } else { label }, sink: name, kind })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn outputs_are_recognised() {
        let read = |sink: Value, card: Value| Device::read(&sink, Some(&card)).map(|d| (d.label, d.kind));
        let jack = json!({"node.name": "alsa_output.pci.HiFi__Headphones__sink", "device.api": "alsa",
            "node.description": "Core Ultra Processors HD Audio Headphones", "device.profile.description": "Headphones",
            "device.icon_name": "audio-headphones"});
        assert_eq!(read(jack, json!({})), Some(("Headphones".to_owned(), Kind::Headphones)));
        let pods =
            json!({"node.name": "bluez_output.AA.1", "node.description": "AirPods  Pro", "device.api": "bluez5"});
        assert_eq!(read(pods, json!({})), Some(("AirPods Pro".to_owned(), Kind::Headphones)));
        let box_ = json!({"node.name": "bluez_output.BB.1", "node.description": "Living Room Speaker"});
        assert_eq!(
            read(box_.clone(), json!({"device.form-factor": "speaker"})),
            Some(("Living Room Speaker".to_owned(), Kind::Speakers))
        );
        assert_eq!(read(box_, json!({"device.form-factor": "headset"})).unwrap().1, Kind::Headphones);
        assert_eq!(
            read(json!({"node.name": SPEAKER, "node.description": "x"}), json!({})),
            Some((String::new(), Kind::Laptop))
        );
        assert_eq!(read(json!({"node.name": "auto_null"}), json!({})), None);
        assert_eq!(read(json!({}), json!({})), None);
    }

    #[test]
    fn an_effect_never_carries_the_name_of_its_output() {
        let jack = Device { sink: SPEAKER.replace("Speaker", "Headphones"), label: "x".into(), kind: Kind::Headphones };
        assert_eq!(jack.node(), jack.node());
        assert!(jack.node().starts_with("boomlet_") && !jack.node().contains("sof_sdw"));
        assert_ne!(jack.node(), Device { sink: "other".into(), ..jack.clone() }.node());
        assert_eq!(Device::laptop().node(), "speaker_nendang");
    }
}
