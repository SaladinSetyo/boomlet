//! Writes the PipeWire filter-chain: 114 small built-in filters that make the sound.
//!
//! This is a port of the Python program in `legacy/speaker-bass`. [`Layout::Original`] writes the same bytes as that
//! program, and `tests/parity.rs` checks it. [`Layout::Twin`], the one in use, only adds a second copy of the
//! equalizer: PipeWire's biquads forget their past when a gain changes, which clicks. So a change goes to the copy that
//! is not heard, and the sound then fades over to it. At rest one copy counts for 1 and the other for 0, which leaves
//! every sample as it was. Change the sound only together with a listening test (see `docs/sound-engine.md`).

use crate::device::{Device, Kind};
use crate::settings::{Path, Settings, Shape, BANDS};
use serde_json::{json, Value};

/// The laptop's speaker as PipeWire names it. The effect attaches to this output and to no other.
pub const SPEAKER: &str = "alsa_output.pci-0000_00_1f.3-platform-sof_sdw.HiFi__Speaker__sink";
/// The start of the effect's node names: `speaker_nendang.input` and `speaker_nendang.output`.
pub const NODE: &str = "speaker_nendang";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Layout {
    Original,
    Twin,
}

type Controls<'a> = &'a [(&'a str, f64)];
/// Four decimals on purpose: these are the digits of the approved sound.
#[allow(clippy::approx_constant)]
const BUTTERWORTH: f64 = 0.7071;
/// What the effects run at.
const RATE: f64 = 48000.0;
const DELAY: &str = "\"max-delay\" = 0.03";

struct Graph {
    settings: Vec<(String, f64)>,
    nodes: Vec<String>,
    links: Vec<String>,
}

impl Graph {
    fn node_with(&mut self, name: &str, label: &str, config: Option<&str>, controls: Controls) -> String {
        let mut all: Vec<(String, f64)> = controls.iter().map(|&(k, v)| (k.to_owned(), v)).collect();
        for (full, value) in &self.settings {
            let Some((node, control)) = full.split_once(':') else { continue };
            if node == name {
                match all.iter_mut().find(|(k, _)| k == control) {
                    Some(entry) => entry.1 = *value,
                    None => all.push((control.to_owned(), *value)),
                }
            }
        }
        let mut line = format!("{{ type = builtin name = {name} label = {label}");
        if let Some(config) = config {
            line += &format!(" config = {{ {config} }}");
        }
        if !all.is_empty() {
            let list: Vec<String> = all.iter().map(|(k, v)| format!("\"{k}\" = {v:?}")).collect();
            line += &format!(" control = {{ {} }}", list.join(" "));
        }
        self.nodes.push(line + " }");
        name.to_owned()
    }

    fn node(&mut self, name: &str, label: &str, controls: Controls) -> String {
        self.node_with(name, label, None, controls)
    }

    fn note(&mut self, text: &str) {
        self.nodes.push(format!("# {text}"));
    }

    fn link(&mut self, output: &str, input: &str) {
        self.links.push(format!("{{ output = \"{output}\" input = \"{input}\" }}"));
    }

    /// A biquad: `kind` is what follows `bq_` in PipeWire's name for it.
    fn bq(&mut self, name: &str, kind: &str, hz: f64, q: f64, gain: f64) -> String {
        self.node(name, &format!("bq_{kind}"), &[("Freq", hz), ("Q", q), ("Gain", gain)])
    }

    fn lin(&mut self, name: &str, mult: f64, add: f64) -> String {
        self.node(name, "linear", &[("Mult", mult), ("Add", add)])
    }

    fn mul(&mut self, name: &str, sources: &[&str]) -> String {
        self.node(name, "mult", &[]);
        for (i, source) in sources.iter().enumerate() {
            self.link(&format!("{source}:Out"), &format!("{name}:In {}", i + 1));
        }
        name.to_owned()
    }

    fn chain(&mut self, nodes: &[&str]) {
        for pair in nodes.windows(2) {
            self.link(&format!("{}:Out", pair[0]), &format!("{}:In", pair[1]));
        }
    }

    fn mono(&mut self, name: &str, a: &str, b: &str) -> String {
        self.node(name, "mixer", &[("Gain 1", 0.5), ("Gain 2", 0.5)]);
        self.link(&format!("{a}:Out"), &format!("{name}:In 1"));
        self.link(&format!("{b}:Out"), &format!("{name}:In 2"));
        name.to_owned()
    }

    /// A slow average, as two filters of one step each. PipeWire counts with 32 bits, which is too coarse for a biquad this
    /// slow: at 2.5 Hz its level is off by almost half. One step at a time it is exact.
    fn slow(&mut self, name: &str, source: &str, hz: f64) -> String {
        let first = self.slow_once(&format!("{name}0"), source, hz);
        self.slow_once(name, &first, hz)
    }

    fn slow_once(&mut self, name: &str, source: &str, hz: f64) -> String {
        let keeps = (-std::f64::consts::TAU * hz / RATE).exp();
        let coefficients = format!(
            "coefficients = [ {{ rate = {RATE:.0} b0 = {:.9} b1 = 0.0 b2 = 0.0 a0 = 1.0 a1 = {:.9} a2 = 0.0 }} ]",
            1.0 - keeps,
            -keeps
        );
        let filter = self.node_with(name, "bq_raw", Some(&coefficients), &[]);
        self.chain(&[source, &filter]);
        filter
    }

    /// A gain that keeps the peaks of a tone at `limit`, and never goes below `least`.
    fn hold(&mut self, name: &str, source: &str, hz: f64, limit: f64, least: f64) -> String {
        let abs = self.node(&format!("{name}abs"), "abs", &[]);
        self.chain(&[source, &abs]);
        let level = self.slow(&format!("{name}env"), &abs, hz);
        // The average of a tone is 1.57 times below its peak.
        let scaled = self.lin(&format!("{name}k"), 1.57 / limit, 0.001);
        let inverse = self.node(&format!("{name}inv"), "recip", &[]);
        let gain = self.node(&format!("{name}gain"), "clamp", &[("Min", least), ("Max", 1.0)]);
        self.chain(&[&level, &scaled, &inverse, &gain]);
        gain
    }

    /// (fast level / slow level) to a power: jumps only when something hits.
    fn attack(&mut self, p: &str, source: &str, fast: f64, slow: f64, scale: f64, power: usize) {
        let abs = self.node(&format!("{p}abs"), "abs", &[]);
        self.chain(&[source, &abs]);
        let quick = self.bq(&format!("{p}fast"), "lowpass", fast, 0.5, 0.0);
        self.chain(&[&abs, &quick]);
        let lazy = self.bq(&format!("{p}slow"), "lowpass", slow, 0.5, 0.0);
        self.chain(&[&abs, &lazy]);
        self.ratio(p, &quick, &lazy, scale, power);
    }

    /// The same with an exact slow level.
    fn attack_exact(&mut self, p: &str, source: &str, fast: f64, slow: f64, scale: f64, power: usize) {
        let abs = self.node(&format!("{p}abs"), "abs", &[]);
        self.chain(&[source, &abs]);
        let quick = self.bq(&format!("{p}fast"), "lowpass", fast, 0.5, 0.0);
        self.chain(&[&abs, &quick]);
        let lazy = self.slow(&format!("{p}slow"), &abs, slow);
        self.ratio(p, &quick, &lazy, scale, power);
    }

    fn ratio(&mut self, p: &str, quick: &str, lazy: &str, scale: f64, power: usize) {
        let scaled = self.lin(&format!("{p}slowk"), scale, 0.0015);
        let inverse = self.node(&format!("{p}inv"), "recip", &[]);
        self.chain(&[lazy, &scaled, &inverse]);
        let sources: Vec<&str> = [quick, inverse.as_str()].repeat(power);
        self.mul(&format!("{p}ratio"), &sources);
    }
}

impl Graph {
    /// A gain that moves smoothly to the value of its control, `name:Add`. It is a constant, made from a sound that is
    /// turned down to nothing, behind a slow filter. A gain that jumps clicks; this one cannot.
    fn glide(&mut self, name: &str) -> String {
        let value = self.lin(name, 0.0, 0.0);
        let smooth = self.bq(&format!("{name}~"), "lowpass", 30.0, 0.5, 0.0);
        self.chain(&["srcL", &value, &smooth]);
        smooth
    }

    /// Goes from one sound to another as `name:Add` goes from 0 to 1. Returns the gains of the two.
    fn crossing(&mut self, name: &str) -> (String, String) {
        let glide = self.glide(name);
        let second = self.node(&format!("{name}2"), "clamp", &[("Min", 0.0), ("Max", 1.0)]);
        let first = self.lin(&format!("{name}1"), -1.0, 1.0);
        self.chain(&[&glide, &second, &first]);
        (first, second)
    }

    /// One sound times its gain, plus another times its own.
    fn blend(&mut self, name: &str, first: [&str; 2], second: [&str; 2]) -> String {
        let a = self.mul(&format!("{name}a"), &first);
        let b = self.mul(&format!("{name}b"), &second);
        self.plus(name, &[&a, &b])
    }

    fn plus(&mut self, name: &str, sources: &[&str]) -> String {
        let gains: Vec<String> = (1..=sources.len()).map(|i| format!("Gain {i}")).collect();
        let all: Vec<(&str, f64)> = gains.iter().map(|gain| (gain.as_str(), 1.0)).collect();
        self.node(name, "mixer", &all);
        for (i, source) in sources.iter().enumerate() {
            self.link(&format!("{source}:Out"), &format!("{name}:In {}", i + 1));
        }
        name.to_owned()
    }
}

/// One path of the equalizer for one side: the turn-down and the six bands. Returns its last filter.
fn equalizer(g: &mut Graph, side: char, path: Path, source: &str) -> String {
    let tag = path.tag();
    let mut row = vec![source.to_owned(), g.lin(&format!("eqpre{side}{tag}"), 1.0, 0.0)];
    for (i, band) in BANDS.iter().enumerate() {
        let kind = match band.shape {
            Shape::LowShelf => "lowshelf",
            Shape::Peaking => "peaking",
            Shape::HighShelf => "highshelf",
        };
        row.push(g.bq(&format!("eq{}{side}{tag}", i + 1), kind, band.hz, band.q, 0.0));
    }
    g.chain(&row.iter().map(String::as_str).collect::<Vec<_>>());
    row.pop().unwrap_or_default()
}

/// The whole configuration file for `settings`. `target` is the output it attaches to; `suffix` keeps a test copy's
/// node names apart from the real ones.
pub fn build(settings: &Settings, layout: Layout, target: &str, suffix: &str) -> String {
    let controls = [settings.eq_controls(Path::A), settings.eq_controls(Path::B), settings.level_controls()].concat();
    let mut g = Graph { settings: controls, nodes: Vec::new(), links: Vec::new() };
    let sides = ['L', 'R'];

    g.note("0. EQ bawaan (bernilai 0 dB bila eq off)");
    for c in sides {
        let source = g.node(&format!("src{c}"), "copy", &[]);
        if layout == Layout::Original {
            let last = equalizer(&mut g, c, Path::A, &source);
            let end = g.node(&format!("in{c}"), "copy", &[]);
            g.chain(&[&last, &end]);
            continue;
        }
        let ends = [Path::A, Path::B].map(|path| equalizer(&mut g, c, path, &source));
        let swap = g.node(&format!("swap{c}"), "mixer", &[("Gain 1", 1.0), ("Gain 2", 0.0)]);
        for (i, end) in ends.iter().enumerate() {
            g.link(&format!("{end}:Out"), &format!("{swap}:In {}", i + 1));
        }
        let end = g.node(&format!("in{c}"), "copy", &[]);
        g.chain(&[&swap, &end]);
    }

    g.note("1. Buang sub-bass yang tidak bisa dibunyikan speaker; audio ditunda 10 ms supaya pukulan terdeteksi lebih dulu");
    for c in sides {
        let a = g.bq(&format!("hpa{c}"), "highpass", 65.0, 0.5412, 0.0);
        let b = g.bq(&format!("hpb{c}"), "highpass", 65.0, 1.3066, 0.0);
        let d = g.node_with(&format!("dly{c}"), "delay", Some(DELAY), &[("Delay (s)", 0.010)]);
        g.chain(&[&format!("in{c}"), &a, &b, &d]);
    }

    g.note("2. Pisah tiga pita: bass < 200 Hz, tengah, treble > 2200 Hz");
    for c in sides {
        let split = [
            (format!("dly{c}"), "loa", "lob", "lowpass", 200.0),
            (format!("dly{c}"), "ha", "hb", "highpass", 200.0),
            (format!("hb{c}"), "mia", "mib", "lowpass", 2200.0),
            (format!("hb{c}"), "tra", "trb", "highpass", 2200.0),
        ];
        for (from, first, second, kind, hz) in split {
            let a = g.bq(&format!("{first}{c}"), kind, hz, BUTTERWORTH, 0.0);
            let b = g.bq(&format!("{second}{c}"), kind, hz, BUTTERWORTH, 0.0);
            g.chain(&[&from, &a, &b]);
        }
    }

    g.note("3. Kick: bass berkelanjutan diratakan pelan, pukulan dinaikkan");
    let mono = g.mono("scmono", "hpbL", "hpbR");
    let (a, b) = (g.bq("sclo1", "lowpass", 200.0, BUTTERWORTH, 0.0), g.bq("sclo2", "lowpass", 200.0, BUTTERWORTH, 0.0));
    g.chain(&[&mono, &a, &b]);
    g.attack("k", "sclo2", 28.0, 2.5, 1.2, 4);
    let kick = g.node("kickgain", "clamp", &[("Min", 0.7), ("Max", 2.0)]);
    g.chain(&["kratio", &kick]);
    let env = g.bq("bassenv", "lowpass", 1.5, 0.5, 0.0);
    let scaled = g.lin("bassk", 7.0, 0.001);
    let inverse = g.node("bassinv", "recip", &[]);
    let limit = g.node("basslim", "clamp", &[("Min", 0.25), ("Max", 1.0)]);
    g.chain(&["kabs", &env, &scaled, &inverse, &limit]);
    for c in sides {
        let body = g.bq(&format!("body{c}"), "peaking", 130.0, 0.9, 2.0);
        let level = g.lin(&format!("lowlvl{c}"), 1.0, 0.0);
        g.chain(&[&format!("lob{c}"), &body, &level]);
        g.mul(&format!("low{c}"), &[&level, "kickgain", "basslim"]);
    }

    g.note("4. Treble: kejernihan dinaikkan, ketukan snare / hi-hat / klik kick dipertegas");
    let (a, b) =
        (g.bq("schi1", "highpass", 2200.0, BUTTERWORTH, 0.0), g.bq("schi2", "highpass", 2200.0, BUTTERWORTH, 0.0));
    g.chain(&["scmono", &a, &b]);
    g.attack("t", "schi2", 60.0, 4.0, 1.1, 2);
    let snap = g.node("snapgain", "clamp", &[("Min", 1.0), ("Max", 1.5)]);
    g.chain(&["tratio", &snap]);
    for c in sides {
        let presence = g.bq(&format!("pres{c}"), "peaking", 3600.0, 0.9, 0.0);
        let air = g.bq(&format!("air{c}"), "highshelf", 7000.0, BUTTERWORTH, 0.0);
        g.chain(&[&format!("trb{c}"), &presence, &air]);
        g.mul(&format!("hi{c}"), &[&air, "snapgain"]);
    }

    g.note("5. Bass psikoakustik: nada < 110 Hz menjadi harmonik yang sanggup dibunyikan speaker");
    let row = [
        g.mono("submono", "inL", "inR"),
        g.bq("sub0", "highpass", 30.0, BUTTERWORTH, 0.0),
        g.bq("sub1", "lowpass", 105.0, BUTTERWORTH, 0.0),
        g.bq("sub2", "lowpass", 105.0, BUTTERWORTH, 0.0),
        g.node("subabs", "abs", &[]),
        g.bq("har1", "highpass", 95.0, BUTTERWORTH, 0.0),
        g.bq("har2", "highpass", 95.0, BUTTERWORTH, 0.0),
        g.bq("har3", "lowpass", 380.0, BUTTERWORTH, 0.0),
        g.node_with("hardly", "delay", Some(DELAY), &[("Delay (s)", 0.010)]),
    ];
    g.chain(&row.iter().map(String::as_str).collect::<Vec<_>>());
    g.mul("harm", &["hardly", "kickgain", "basslim"]);

    g.note("6. Gabungkan, kurangi dengung 380 Hz, lalu batas halus supaya tidak pecah");
    for c in sides {
        let sum = g.node(&format!("sum{c}"), "mixer", &[("Gain 1", 1.0), ("Gain 2", 1.0), ("Gain 3", 1.0)]);
        let mud = g.bq(&format!("mud{c}"), "peaking", 380.0, 0.9, -3.0);
        g.chain(&[&format!("mib{c}"), &mud]);
        for (i, part) in [format!("low{c}"), mud, format!("hi{c}"), "harm".to_owned()].iter().enumerate() {
            g.link(&format!("{part}:Out"), &format!("{sum}:In {}", i + 1));
        }
        let pre = g.lin(&format!("pre{c}"), 1.0, 0.0);
        let abs = g.node(&format!("abs{c}"), "abs", &[]);
        g.chain(&[&sum, &pre, &abs]);
    }
    g.node("peak", "max", &[]);
    g.link("absL:Out", "peak:In 1");
    g.link("absR:Out", "peak:In 2");
    let env = g.bq("limenv", "lowpass", 20.0, 0.5, 0.0);
    let scaled = g.lin("limk", 1.5, 0.001);
    let inverse = g.node("liminv", "recip", &[]);
    let limit = g.node("limgain", "clamp", &[("Min", 0.0), ("Max", 1.0)]);
    g.chain(&["peak", &env, &scaled, &inverse, &limit]);
    for c in sides {
        // y = x / (1 + x^4)^(1/4)
        let limited = g.mul(&format!("lim{c}"), &[&format!("pre{c}"), "limgain"]);
        let fourth = g.mul(&format!("p4{c}"), &[limited.as_str(); 4]);
        let plus = g.lin(&format!("p4k{c}"), 1.0, 1.0);
        let root1 = g.node(&format!("rt1{c}"), "sqrt", &[]);
        let root2 = g.node(&format!("rt2{c}"), "sqrt", &[]);
        let soft = g.node(&format!("soft{c}"), "recip", &[]);
        g.chain(&[&fourth, &plus, &root1, &root2, &soft]);
        let sat = g.mul(&format!("sat{c}"), &[&limited, &soft]);
        let out = g.lin(&format!("out{c}"), 0.97, 0.0);
        g.chain(&[&sat, &out]);
    }

    let gap = "\n                    ";
    let (nodes, links, json) = (g.nodes.join(gap), g.links.join(gap), settings.to_json());
    format!(
        r#"# Speaker Nendang: bass bulat, kick dan treble tegas untuk speaker laptop MSI. Dibuat oleh perintah speaker-bass.
# setelan: {json}
# Hanya aktif di speaker laptop; headphone dan HDMI tidak terpengaruh.
# Hapus total: hapus file ini lalu jalankan  systemctl --user restart filter-chain
context.modules = [
    {{ name = libpipewire-module-filter-chain
        args = {{
            node.description = "Speaker Nendang"
            media.name       = "Speaker Nendang"
            filter.graph = {{
                nodes = [
                    {nodes}
                ]
                links = [
                    {links}
                ]
                inputs  = [ "srcL:In" "srcR:In" ]
                outputs = [ "outL:Out" "outR:Out" ]
            }}
            audio.rate = 48000
            audio.channels = 2
            audio.position = [ FL FR ]
            capture.props = {{
                node.name   = "{NODE}{suffix}.input"
                media.class = Audio/Sink
                filter.smart = true
                filter.smart.name = "{NODE}{suffix}"
                filter.smart.target = {{ node.name = "{target}" }}
            }}
            playback.props = {{
                node.name    = "{NODE}{suffix}.output"
                node.passive = true
            }}
        }}
    }}
]
"#
    )
}

/// What is below 50 Hz as the same note an octave higher.
fn octave_up(g: &mut Graph) -> String {
    let mono = g.mono("deepmono", "toneL", "toneR");
    let row = [
        mono,
        g.bq("deep1", "highpass", 26.0, BUTTERWORTH, 0.0),
        g.bq("deep2", "lowpass", 50.0, BUTTERWORTH, 0.0),
        g.bq("deep3", "lowpass", 50.0, BUTTERWORTH, 0.0),
        g.node("deepfold", "abs", &[]),
        g.bq("deep4", "highpass", 62.0, BUTTERWORTH, 0.0),
        g.bq("deep5", "highpass", 62.0, BUTTERWORTH, 0.0),
        g.bq("deep6", "lowpass", 95.0, BUTTERWORTH, 0.0),
    ];
    g.chain(&row.iter().map(String::as_str).collect::<Vec<_>>());
    let amount = g.glide("deep");
    let octave = g.mul("octave", &["deep6", &amount, "kickgain"]);
    let even = g.hold("octave_", &octave, 6.0, 0.25, 0.2);
    g.mul("octaveup", &[&octave, &even])
}

/// Everything below 200 Hz on headphones. They play the lowest notes themselves, but an ear hears little of those. An
/// octave up joins them.
fn round_bass(g: &mut Graph) -> [String; 2] {
    g.note("2a. What is below 50 Hz is heard an octave higher as well, from bass 5 up");
    let octave = octave_up(g);
    // The lowest notes take up most of the room and are heard least. Some of them makes way for the octave.
    let (whole, trimmed) = g.crossing("floor");
    ['L', 'R'].map(|c| {
        let lob = format!("lob{c}");
        let floor = g.bq(&format!("floor{c}"), "highpass", 42.0, 0.9, 0.0);
        g.chain(&[&lob, &floor]);
        let both = g.blend(&format!("lows{c}"), [&lob, &whole], [&floor, &trimmed]);
        let kick = g.mul(&format!("kicked{c}"), &[&both, "kickgain"]);
        g.plus(&format!("low{c}"), &[&kick, &octave])
    })
}

/// Everything below 200 Hz for a speaker in a box. Such a box plays little below 50 Hz, where much of today's music has
/// its bass, and loud songs leave no room to turn anything up. So what it cannot play is moved an octave up, and the bass
/// watches itself: it fills in while a song is quiet, and steps back behind a kick when a song is full. Returns the last
/// filter of each side.
fn deep_bass(g: &mut Graph) -> [String; 2] {
    let sides = ['L', 'R'];
    g.note("2a. Bass for a speaker in a box. What it cannot play uses up the room for the rest, so that goes");
    for c in sides {
        let floor = g.bq(&format!("floor{c}"), "highpass", 42.0, 0.9, 0.0);
        let punch = g.bq(&format!("punch{c}"), "bandpass", 145.0, 0.9, 0.0);
        g.chain(&[&format!("lob{c}"), &floor, &punch]);
    }
    g.note(
        "2b. Below 50 Hz becomes the same note an octave higher, as loud as the note was, and no louder than a limit",
    );
    let octave = octave_up(g);

    g.note("2c. Around 145 Hz a kick swells instead of hitting: no more of it there, and less when it is loud already");
    let mono = g.mono("punchmono", "punchL", "punchR");
    let held = g.hold("punch_", &mono, 14.0, 0.14, 0.35);
    let less = g.lin("punchless", 1.0, -1.0);
    g.chain(&[&held, &less]);
    let kickless = g.lin("kickless", -1.0, 0.0);
    g.chain(&["kickpart", &kickless]);
    let change = g.plus("punchmore", &[&less, &kickless]);
    let all = sides.map(|c| {
        let kick = g.mul(&format!("kicked{c}"), &[&format!("floor{c}"), "kickgain"]);
        let punch = g.mul(&format!("punched{c}"), &[&format!("punch{c}"), &change]);
        g.plus(&format!("deep{c}"), &[&kick, &punch, &octave])
    });

    g.note("2d. Held bass makes room for the next kick, and a quiet song gets more bass");
    let mono = g.mono("heldmono", &all[0], &all[1]);
    let held = g.hold("held_", &mono, 5.0, 0.5, 0.3);
    let held_part = g.lin("heldpart", 0.8, 0.2);
    g.chain(&[&held, &held_part]);
    let song = g.mono("songmono", "srcL", "srcR");
    let abs = g.node("songabs", "abs", &[]);
    g.chain(&[&song, &abs]);
    let level = g.slow_once("songenv", &abs, 0.5);
    // Open while the average of the song is below 0.075, closed from 0.15.
    let quiet = g.lin("quietk", -2.0 / 0.15, 2.0);
    let open = g.node("quiet", "clamp", &[("Min", 0.0), ("Max", 1.0)]);
    g.chain(&[&level, &quiet, &open]);
    let amount = g.glide("lift");
    let some = g.mul("lifted", &[&open, &amount]);
    let lift = g.lin("liftgain", 1.0, 1.0);
    g.chain(&[&some, &lift]);
    [0, 1].map(|i| g.mul(&format!("low{}", sides[i]), &[&all[i], &held_part, &lift]))
}

/// The file for an output other than the laptop's speaker.
///
/// It has the same equalizer and the same way to make kicks land, but none of what only a laptop needs. Speakers and
/// headphones have the bass above instead. What is new is space. On headphones a little of each side reaches the other ear, as it does in a
/// room, with a few quiet reflections; what is in the middle keeps its tone. On speakers what differs between the sides is
/// turned up, above the bass.
///
/// While nothing is turned up or down, the sound goes around all of it, limiter included.
pub fn build_outside(settings: &Settings, device: &Device) -> String {
    let equalizers = [settings.eq_controls(Path::A), settings.eq_controls(Path::B)].concat();
    let controls = [equalizers, settings.level_controls(), settings.path_controls(Path::A)].concat();
    let mut g = Graph { settings: controls, nodes: Vec::new(), links: Vec::new() };
    let sides = ['L', 'R'];

    g.note("0. Equalizer, bass and treble, twice, so they can change without a click");
    for c in sides {
        g.node(&format!("src{c}"), "copy", &[]);
    }
    let (first, second) = g.crossing("pick");
    for c in sides {
        let ends = [Path::A, Path::B].map(|path| {
            let last = equalizer(&mut g, c, path, &format!("src{c}"));
            let tag = path.tag();
            let full = g.bq(&format!("full{c}{tag}"), "lowshelf", 130.0, BUTTERWORTH, 0.0);
            let presence = g.bq(&format!("pres{c}{tag}"), "peaking", 3600.0, 0.9, 0.0);
            let air = g.bq(&format!("air{c}{tag}"), "highshelf", 7000.0, BUTTERWORTH, 0.0);
            g.chain(&[&last, &full, &presence, &air]);
            air
        });
        let one = g.blend(&format!("tone{c}"), [&ends[0], &first], [&ends[1], &second]);
        let late = g.node_with(&format!("dly{c}"), "delay", Some(DELAY), &[("Delay (s)", 0.010)]);
        g.chain(&[&one, &late]);
    }

    g.note("1. Three ranges: below 200 Hz, the middle, above 2200 Hz");
    for c in sides {
        for (from, first, second, kind, hz) in [
            (format!("dly{c}"), "loa", "lob", "lowpass", 200.0),
            (format!("dly{c}"), "ha", "hb", "highpass", 200.0),
            (format!("hb{c}"), "mia", "mib", "lowpass", 2200.0),
            (format!("hb{c}"), "tra", "trb", "highpass", 2200.0),
        ] {
            let a = g.bq(&format!("{first}{c}"), kind, hz, BUTTERWORTH, 0.0);
            let b = g.bq(&format!("{second}{c}"), kind, hz, BUTTERWORTH, 0.0);
            g.chain(&[&from, &a, &b]);
        }
    }

    g.note("2. Kick and treble: hits are found 10 ms before they are heard, and turned up");
    let speakers = settings.kind == Kind::Speakers;
    let mono = g.mono("scmono", "toneL", "toneR");
    for (p, name, kind, hz, fast, slow, scale, power, least) in [
        ("k", "kick", "lowpass", 200.0, 28.0, 2.5, if speakers { 1.66 } else { 1.2 }, 4, 0.7),
        ("t", "snap", "highpass", 2200.0, 60.0, 4.0, 1.1, 2, 1.0),
    ] {
        let a = g.bq(&format!("{p}sc1"), kind, hz, BUTTERWORTH, 0.0);
        let b = g.bq(&format!("{p}sc2"), kind, hz, BUTTERWORTH, 0.0);
        g.chain(&[&mono, &a, &b]);
        if speakers {
            g.attack_exact(p, &b, fast, slow, scale, power);
        } else {
            g.attack(p, &b, fast, slow, scale, power);
        }
        // gain = 1 + amount x (hit - 1)
        let hit = g.node(&format!("{name}hit"), "clamp", &[("Min", least), ("Max", 1.6)]);
        let over = g.lin(&format!("{name}over"), 1.0, -1.0);
        g.chain(&[&format!("{p}ratio"), &hit, &over]);
        let amount = g.glide(name);
        let mut part = g.mul(&format!("{name}part"), &[&over, &amount]);
        if name == "snap" {
            // The beater of a kick is up here, and it gets louder with its kick.
            let hits = g.node("beater", "clamp", &[("Min", 0.0), ("Max", 1.0)]);
            g.chain(&["kickpart", &hits]);
            let some = if speakers {
                let some = g.lin("beaterk", 0.85, 0.0);
                g.chain(&[&hits, &some]);
                some
            } else {
                let amount = g.glide("beat");
                g.mul("beaterk", &[&hits, &amount])
            };
            part = g.plus("snapsum", &[&part, &some]);
        }
        let gain = g.lin(&format!("{name}gain"), 1.0, 1.0);
        g.chain(&[&part, &gain]);
    }
    let lows = if speakers { deep_bass(&mut g) } else { round_bass(&mut g) };
    for (c, low) in sides.into_iter().zip(&lows) {
        let high = g.mul(&format!("hi{c}"), &[&format!("trb{c}"), "snapgain"]);
        g.plus(&format!("sum{c}"), &[low, &format!("mib{c}"), &high]);
    }

    g.note("3. Space: what differs between the sides is all that crosses or widens, so the middle stays as it is");
    let minus = g.lin("minusR", -1.0, 0.0);
    g.chain(&["sumR", &minus]);
    let apart = g.plus("apart", &["sumL", &minus]);
    // Sound takes about 0.3 ms longer to the far ear, and the head keeps the treble away from it.
    let late = g.node_with("crossdly", "delay", Some(DELAY), &[("Delay (s)", 0.0003)]);
    let far = g.bq("crosslow", "lowpass", 700.0, 0.5, 0.0);
    g.chain(&[&apart, &late, &far]);
    let above = g.bq("widehigh", "highpass", 250.0, BUTTERWORTH, 0.0);
    g.chain(&[&apart, &above]);
    for (name, from) in [("cross", &far), ("wide", &above)] {
        let amount = g.glide(name);
        let some = g.mul(&format!("{name}ed"), &[from, &amount]);
        let less = g.lin(&format!("{name}less"), -1.0, 0.0);
        g.chain(&[&some, &less]);
    }
    let amount = g.glide("room");
    // Two reflections for each ear, one from each side, at times that share no rhythm.
    for (c, far, near, far_time, near_time) in [('L', 'R', 'L', 0.0137, 0.0231), ('R', 'L', 'R', 0.0173, 0.0287)] {
        let a = g.node_with(&format!("wall{c}1"), "delay", Some(DELAY), &[("Delay (s)", far_time)]);
        let b = g.node_with(&format!("wall{c}2"), "delay", Some(DELAY), &[("Delay (s)", near_time)]);
        g.chain(&[&format!("sum{far}"), &a]);
        g.chain(&[&format!("sum{near}"), &b]);
        let both = g.plus(&format!("walls{c}"), &[&a, &b]);
        let thin = g.bq(&format!("room{c}1"), "highpass", 200.0, BUTTERWORTH, 0.0);
        let soft = g.bq(&format!("room{c}2"), "lowpass", 5000.0, BUTTERWORTH, 0.0);
        let level = g.lin(&format!("room{c}3"), 0.6, 0.0);
        g.chain(&[&both, &thin, &soft, &level]);
        g.mul(&format!("room{c}"), &[&level, &amount]);
    }
    for (c, crossing, widening) in [('L', "crossless", "wideed"), ('R', "crossed", "wideless")] {
        let space = g.plus(&format!("spc{c}"), &[&format!("sum{c}"), crossing, widening, &format!("room{c}")]);
        let abs = g.node(&format!("abs{c}"), "abs", &[]);
        g.chain(&[&space, &abs]);
    }

    g.note("4. A limiter for both sides together, then a soft ceiling that leaves normal levels alone");
    g.node("peak", "max", &[]);
    g.link("absL:Out", "peak:In 1");
    g.link("absR:Out", "peak:In 2");
    let env = g.bq("limenv", "lowpass", 20.0, 0.5, 0.0);
    let scaled = g.lin("limk", 1.5, 0.001);
    let inverse = g.node("liminv", "recip", &[]);
    let limit = g.node("limgain", "clamp", &[("Min", 0.0), ("Max", 1.0)]);
    g.chain(&["peak", &env, &scaled, &inverse, &limit]);
    // When there is no room left, the bass gives way first. Voices keep more than two thirds of their level.
    if speakers {
        let rest = g.lin("limrest", 0.3, 0.7);
        g.chain(&["limgain", &rest]);
    } else {
        // On headphones only as much as there is bass to give: at `share` 1 everything gives way alike.
        let less = g.lin("limless", -1.0, 1.0);
        g.chain(&["limgain", &less]);
        let (share, _) = g.crossing("share");
        let some = g.mul("limsome", &[&less, &share]);
        let rest = g.lin("limrest", -1.0, 1.0);
        g.chain(&[&some, &rest]);
    }
    for (c, low) in sides.into_iter().zip(&lows) {
        // y = x / (1 + x^8)^(1/8)
        let limited = {
            let others = g.node(&format!("rest{c}"), "mixer", &[("Gain 1", 1.0), ("Gain 2", -1.0)]);
            g.link(&format!("spc{c}:Out"), &format!("{others}:In 1"));
            g.link(&format!("{low}:Out"), &format!("{others}:In 2"));
            let others = g.mul(&format!("limr{c}"), &[&others, "limrest"]);
            let bass = g.mul(&format!("limb{c}"), &[low, "limgain"]);
            g.plus(&format!("lim{c}"), &[&others, &bass])
        };
        let eighth = g.mul(&format!("p8{c}"), &[&limited; 8].map(String::as_str));
        let plus = g.lin(&format!("p8k{c}"), 1.0, 1.0);
        let roots = [1, 2, 3].map(|i| g.node(&format!("rt{i}{c}"), "sqrt", &[]));
        let soft = g.node(&format!("soft{c}"), "recip", &[]);
        g.chain(&[&eighth, &plus, &roots[0], &roots[1], &roots[2], &soft]);
        let sat = g.mul(&format!("sat{c}"), &[&limited, &soft]);
        let out = g.lin(&format!("out{c}"), 0.99, 0.0);
        g.chain(&[&sat, &out]);
    }

    g.note("5. Flat goes around all of this");
    let (plain, shaped) = g.crossing("shaped");
    for c in sides {
        g.blend(&format!("end{c}"), [&format!("dly{c}"), &plain], [&format!("out{c}"), &shaped]);
    }

    let gap = "\n                    ";
    let (nodes, links, line) = (g.nodes.join(gap), g.links.join(gap), settings.to_json());
    let (node, about) = (device.node(), json!({"sink": device.sink, "label": device.label}));
    let (title, target) = (json!(format!("Boomlet ({})", device.label)), json!(device.sink));
    format!(
        r#"# Written by Boomlet for one output of this computer. Change it in Boomlet, not here.
# device: {about}
# setelan: {line}
# To remove it: delete this file, then run  systemctl --user restart filter-chain
context.modules = [
    {{ name = libpipewire-module-filter-chain
        flags = [ nofail ]
        args = {{
            node.description = {title}
            media.name       = {title}
            filter.graph = {{
                nodes = [
                    {nodes}
                ]
                links = [
                    {links}
                ]
                inputs  = [ "srcL:In" "srcR:In" ]
                outputs = [ "endL:Out" "endR:Out" ]
            }}
            audio.rate = 48000
            audio.channels = 2
            audio.position = [ FL FR ]
            capture.props = {{
                node.name   = "{node}.input"
                media.class = Audio/Sink
                filter.smart = true
                filter.smart.name = "{node}"
                filter.smart.target = {{ node.name = {target} }}
            }}
            playback.props = {{
                node.name    = "{node}.output"
                node.passive = true
            }}
        }}
    }}
]
"#
    )
}

/// The output a file was written for; `None` for the laptop's own file, which does not say.
pub fn read_device(conf: &str) -> Option<Device> {
    let about: Value = conf.lines().find_map(|line| serde_json::from_str(line.strip_prefix("# device: ")?).ok())?;
    let kind = read_settings(conf)?.kind;
    Some(Device { sink: about["sink"].as_str()?.to_owned(), label: about["label"].as_str()?.to_owned(), kind })
}

/// The settings a configuration file was written with.
pub fn read_settings(conf: &str) -> Option<Settings> {
    conf.lines().find_map(|line| Settings::from_json(line.strip_prefix("# setelan: ")?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_for_another_output_says_what_it_is_for() {
        let device =
            Device { sink: "bluez_output.AA.1".into(), label: "Ana's \"R&B\" box".into(), kind: Kind::Speakers };
        let settings = Settings { space: 3, bass: 2, ..Settings::start(Kind::Speakers) };
        let conf = build_outside(&settings, &device);
        assert_eq!((read_device(&conf), read_settings(&conf)), (Some(device), Some(settings)));
        assert_eq!(read_device(&build(&Settings::default(), Layout::Twin, SPEAKER, "")), None);
        // Whatever a device calls itself, it stays inside its quotes.
        assert!(conf.contains(r#"node.description = "Boomlet (Ana's \"R&B\" box)""#));
    }

    /// Every control the settings change exists in the graph, and every link joins two filters that are there.
    #[test]
    fn the_graphs_hold_together() {
        let outside = [Kind::Headphones, Kind::Speakers].map(|kind| {
            let start = Settings::start(kind);
            (build_outside(&start, &Device { sink: "s".into(), label: "l".into(), kind }), start)
        });
        let laptop = (build(&Settings::default(), Layout::Twin, SPEAKER, ""), Settings::default());
        for (conf, settings) in outside.into_iter().chain([laptop]) {
            let names: Vec<&str> = conf
                .lines()
                .filter_map(|l| l.trim().strip_prefix("{ type = builtin name = ")?.split(' ').next())
                .collect();
            let mut unique = names.clone();
            unique.sort_unstable();
            unique.dedup();
            assert_eq!(unique.len(), names.len(), "a name is used twice");
            for line in conf.lines().filter(|l| l.contains("output = \"") && l.contains("input = \"")) {
                for end in line.split('"').skip(1).step_by(2) {
                    assert!(names.contains(&end.split(':').next().unwrap()), "{end} leads nowhere");
                }
            }
            for (control, _) in
                [settings.eq_controls(Path::B), settings.level_controls(), settings.path_controls(Path::B)].concat()
            {
                assert!(names.contains(&control.split(':').next().unwrap()), "{control} does not exist");
            }
        }
    }
}
