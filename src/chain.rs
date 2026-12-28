//! Writes the PipeWire filter-chain: 114 small built-in filters that make the sound.
//!
//! This is a port of the Python program in `legacy/speaker-bass`. [`Layout::Original`] writes the same bytes as that
//! program, and `tests/parity.rs` checks it. [`Layout::Twin`], the one in use, only adds a second copy of the
//! equalizer: PipeWire's biquads forget their past when a gain changes, which clicks. So a change goes to the copy that
//! is not heard, and the sound then fades over to it. At rest one copy counts for 1 and the other for 0, which leaves
//! every sample as it was. Change the sound only together with a listening test (see `docs/sound-engine.md`).

use crate::settings::{Path, Settings, Shape, BANDS};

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

    /// (fast level / slow level) to a power: jumps only when something hits.
    fn attack(&mut self, p: &str, source: &str, fast: f64, slow: f64, scale: f64, power: usize) {
        let abs = self.node(&format!("{p}abs"), "abs", &[]);
        self.chain(&[source, &abs]);
        let quick = self.bq(&format!("{p}fast"), "lowpass", fast, 0.5, 0.0);
        self.chain(&[&abs, &quick]);
        let lazy = self.bq(&format!("{p}slow"), "lowpass", slow, 0.5, 0.0);
        let scaled = self.lin(&format!("{p}slowk"), scale, 0.0015);
        let inverse = self.node(&format!("{p}inv"), "recip", &[]);
        self.chain(&[&abs, &lazy, &scaled, &inverse]);
        let sources: Vec<&str> = [quick.as_str(), inverse.as_str()].repeat(power);
        self.mul(&format!("{p}ratio"), &sources);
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

/// The settings a configuration file was written with.
pub fn read_settings(conf: &str) -> Option<Settings> {
    conf.lines().find_map(|line| Settings::from_json(line.strip_prefix("# setelan: ")?))
}
