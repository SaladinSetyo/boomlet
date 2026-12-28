//! The moving wave: how loud each frequency is in what the speaker plays.
//!
//! It listens to the speaker output inside PipeWire, after the effect. It never opens a microphone, and nothing it
//! reads is kept.

use crate::chain::SPEAKER;
use realfft::{num_complex::Complex, RealFftPlanner, RealToComplex};
use std::io::Read;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

pub const POINTS: usize = 128;
pub const LOW_HZ: f64 = 32.0;
pub const HIGH_HZ: f64 = 20_000.0;
const RATE: usize = 48_000;
const SIZE: usize = 4096;
const STEP: usize = RATE / 20;
/// Levels that touch the bottom and the top of the wave, in dB, after `TILT` evens out music's fall towards treble.
const FLOOR_DB: f32 = -60.0;
const RANGE_DB: f32 = 46.0;
const TILT_DB_PER_OCTAVE: f32 = 2.2;

pub type Levels = [f32; POINTS];

/// The frequency of a point; points are evenly spread by ear, not by hertz.
pub fn point_hz(i: usize) -> f64 {
    LOW_HZ * (HIGH_HZ / LOW_HZ).powf(i as f64 / (POINTS - 1) as f64)
}

pub struct Analyzer {
    fft: Arc<dyn RealToComplex<f32>>,
    window: Vec<f32>,
    input: Vec<f32>,
    output: Vec<Complex<f32>>,
}

impl Default for Analyzer {
    fn default() -> Self {
        let fft = RealFftPlanner::new().plan_fft_forward(SIZE);
        let window = (0..SIZE).map(|i| 0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / SIZE as f32).cos()).collect();
        Self { input: fft.make_input_vec(), output: fft.make_output_vec(), fft, window }
    }
}

impl Analyzer {
    /// The level of every point, 0 to 1, for the newest `SIZE` samples.
    pub fn levels(&mut self, samples: &[f32]) -> Levels {
        let mut levels = [0.0; POINTS];
        if samples.len() < SIZE {
            return levels;
        }
        for ((slot, sample), w) in self.input.iter_mut().zip(&samples[samples.len() - SIZE..]).zip(&self.window) {
            *slot = sample * w;
        }
        if self.fft.process(&mut self.input, &mut self.output).is_err() {
            return levels;
        }
        let scale = (4.0 / SIZE as f32).powi(2) / 1.5;
        let power = |bin: usize| self.output.get(bin).map_or(0.0, |c| c.norm_sqr()) * scale;
        let bin_hz = RATE as f64 / SIZE as f64;
        for (i, level) in levels.iter_mut().enumerate() {
            let hz = point_hz(i);
            let (from, to) = ((hz / 1.12 / bin_hz).ceil() as usize, (hz * 1.12 / bin_hz).floor() as usize);
            let sum: f32 = if to > from {
                (from..=to).map(power).sum()
            } else {
                // Down low a point is narrower than a bin: blend the two around it.
                let at = hz / bin_hz;
                let part = at.fract() as f32;
                power(at as usize) * (1.0 - part) + power(at as usize + 1) * part
            };
            let db = 10.0 * (sum + 1e-12).log10() + TILT_DB_PER_OCTAVE * (hz / 1000.0).log2() as f32;
            *level = ((db - FLOOR_DB) / RANGE_DB).clamp(0.0, 1.0);
        }
        smooth(&smooth(&levels))
    }
}

fn smooth(levels: &Levels) -> Levels {
    std::array::from_fn(|i| {
        let (from, to) = (i.saturating_sub(2), (i + 2).min(POINTS - 1));
        levels[from..=to].iter().sum::<f32>() / (to - from + 1) as f32
    })
}

struct Shared {
    latest: Mutex<Option<(Instant, Levels)>>,
    child: Mutex<Option<Child>>,
    stop: AtomicBool,
}

/// Listens to the speaker output on its own thread until dropped.
pub struct Meter(Arc<Shared>);

impl Meter {
    pub fn start() -> Self {
        let shared =
            Arc::new(Shared { latest: Mutex::new(None), child: Mutex::new(None), stop: AtomicBool::new(false) });
        let (worker, keeper) = (shared.clone(), shared.clone());
        thread::spawn(move || keep_connected(&keeper));
        thread::spawn(move || {
            while !worker.stop.load(Ordering::Relaxed) {
                listen(&worker);
                // PipeWire restarted or the speaker is gone: try again a little later.
                for _ in 0..20 {
                    if worker.stop.load(Ordering::Relaxed) {
                        return;
                    }
                    thread::sleep(Duration::from_millis(100));
                }
            }
        });
        Self(shared)
    }

    /// What is playing now; `None` when nothing has arrived for a moment, as when the speaker sleeps.
    pub fn levels(&self) -> Option<Levels> {
        let latest = self.0.latest.lock().ok()?;
        latest.as_ref().filter(|(at, _)| at.elapsed() < Duration::from_millis(150)).map(|(_, levels)| *levels)
    }
}

impl Drop for Meter {
    fn drop(&mut self) {
        self.0.stop.store(true, Ordering::Relaxed);
        if let Some(child) = self.0.child.lock().ok().and_then(|mut c| c.take()).as_mut() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

fn listen(shared: &Shared) {
    let name = meter_name();
    // "Internal" keeps this out of the desktop's list of recording apps: it is a level meter, not a recording.
    let props = format!(
        "{{ media.class = \"Stream/Input/Audio/Internal\" node.name = {name} node.description = \"Boomlet wave\" }}"
    );
    let rate = RATE.to_string();
    let args = ["--target", "0", "-P", &props, "--raw", "--rate", &rate, "--channels", "2", "--format", "f32", "-"];
    let spawned =
        Command::new("pw-record").args(args).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn();
    let Ok(mut child) = spawned else { return };
    let Some(mut audio) = child.stdout.take() else { return };
    if let Ok(mut slot) = shared.child.lock() {
        *slot = Some(child);
    }
    for _ in 0..30 {
        if shared.stop.load(Ordering::Relaxed) || connect() {
            break;
        }
        thread::sleep(Duration::from_millis(100));
    }

    let mut analyzer = Analyzer::default();
    let (mut mono, mut bytes) = (Vec::with_capacity(SIZE + STEP), [0u8; STEP * 8]);
    // Stop is asked before each read: without links nothing arrives, and a read would wait for ever.
    while !shared.stop.load(Ordering::Relaxed) && audio.read_exact(&mut bytes).is_ok() {
        let sample = |b: &[u8]| f32::from_le_bytes([b[0], b[1], b[2], b[3]]);
        mono.extend(bytes.chunks_exact(8).map(|frame| 0.5 * (sample(&frame[..4]) + sample(&frame[4..]))));
        if mono.len() > SIZE {
            mono.drain(..mono.len() - SIZE);
        }
        let levels = analyzer.levels(&mono);
        if let Ok(mut latest) = shared.latest.lock() {
            *latest = Some((Instant::now(), levels));
        }
    }
    if let Some(mut child) = shared.child.lock().ok().and_then(|mut c| c.take()) {
        let _ = child.kill();
        let _ = child.wait();
    }
}

fn meter_name() -> String {
    format!("boomlet_meter_{}", std::process::id())
}

/// Links the speaker's monitor to the meter. The links are passive: they never keep the speaker awake. Returns whether
/// both sides are linked now; links that exist already are refused, which changes nothing.
fn connect() -> bool {
    let link = |side: &str| {
        let (from, to) = (format!("{SPEAKER}:monitor_{side}"), format!("{}:input_{side}", meter_name()));
        Command::new("pw-link").args(["-P", &from, &to]).stderr(Stdio::null()).status().is_ok_and(|s| s.success())
    };
    let (left, right) = (link("FL"), link("FR"));
    left && right
}

/// The speaker is a new one after WirePlumber restarts, and the links to the old one are gone. So whenever the meter has
/// been silent for a while, link it again.
fn keep_connected(shared: &Shared) {
    let mut quiet = 0;
    while !shared.stop.load(Ordering::Relaxed) {
        thread::sleep(Duration::from_millis(250));
        let heard =
            shared.latest.lock().is_ok_and(|l| l.as_ref().is_some_and(|(at, _)| at.elapsed() < Duration::from_secs(1)));
        quiet = if heard { 0 } else { quiet + 1 };
        if quiet >= 16 {
            quiet = 0;
            connect();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(hz: f32, size: f32) -> Vec<f32> {
        (0..SIZE).map(|i| size * (std::f32::consts::TAU * hz * i as f32 / RATE as f32).sin()).collect()
    }

    #[test]
    fn a_tone_peaks_at_its_own_frequency() {
        for hz in [60.0, 150.0, 1000.0, 9000.0] {
            let levels = Analyzer::default().levels(&tone(hz, 0.05));
            let top = (0..POINTS).max_by(|&a, &b| levels[a].total_cmp(&levels[b])).unwrap();
            let octaves = (point_hz(top) / f64::from(hz)).log2().abs();
            assert!(octaves < 0.25, "{hz} Hz showed up at {:.0} Hz", point_hz(top));
        }
    }

    #[test]
    fn levels_stay_between_nothing_and_full() {
        assert_eq!(Analyzer::default().levels(&vec![0.0; SIZE]), [0.0; POINTS]);
        assert_eq!(Analyzer::default().levels(&[0.5; 100]), [0.0; POINTS]);
        assert!(Analyzer::default().levels(&tone(100.0, 1.0)).iter().all(|l| (0.0..=1.0).contains(l)));
    }
}
