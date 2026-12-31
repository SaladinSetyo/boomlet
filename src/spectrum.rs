//! The moving wave: how loud each frequency is in what plays.
//!
//! It listens to the output inside PipeWire, after the effect. It never opens a microphone, and nothing it
//! reads is kept.

use crate::pipewire;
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

/// The last third of a second of sound, and when its newest part arrived.
struct Tape {
    samples: Vec<f32>,
    /// How many samples have ever arrived; the newest one is `end - 1`.
    end: u64,
    at: Option<Instant>,
    /// When something louder than silence last arrived. A speaker that is awake sends silence too.
    loud: Option<Instant>,
    /// The largest number of samples that came in one piece lately. PipeWire delivers sound in blocks.
    block: f64,
}

const TAPE: usize = 16_384;
/// Nothing for this long means the speaker is silent or asleep.
const SILENT: Duration = Duration::from_millis(250);

/// Below this (-80 dB) nothing would show.
const QUIET: f32 = 1e-4;

impl Default for Tape {
    fn default() -> Self {
        Self { samples: vec![0.0; TAPE], end: 0, at: None, loud: None, block: 0.0 }
    }
}

impl Tape {
    fn add(&mut self, new: impl ExactSizeIterator<Item = f32>, now: Instant) {
        self.block = (self.block * 0.99).max(new.len().min(TAPE / 2) as f64);
        for sample in new {
            if sample.abs() > QUIET {
                self.loud = Some(now);
            }
            self.samples[(self.end % TAPE as u64) as usize] = sample;
            self.end += 1;
        }
        self.at = Some(now);
    }

    /// The `SIZE` samples that end at `position`.
    fn until(&self, position: u64) -> Vec<f32> {
        let from = position.saturating_sub(SIZE as u64);
        (from..from + SIZE as u64).map(|i| self.samples[(i % TAPE as u64) as usize]).collect()
    }
}

struct Shared {
    tape: Mutex<Tape>,
    child: Mutex<Option<Child>>,
    /// PipeWire's name for the output to listen to.
    sink: Mutex<String>,
    stop: AtomicBool,
}

/// Listens to an output on its own thread until dropped. It costs next to nothing while nobody looks, so it
/// stays connected, and the wave is there the moment the window is.
pub struct Meter(Arc<Shared>);

impl Meter {
    pub fn start(sink: &str) -> Self {
        let shared = Arc::new(Shared {
            tape: Mutex::default(),
            child: Mutex::new(None),
            sink: Mutex::new(sink.to_owned()),
            stop: AtomicBool::new(false),
        });
        let worker = shared.clone();
        thread::spawn(move || {
            while !worker.stop.load(Ordering::Relaxed) {
                listen(&worker);
                // PipeWire restarted or the speaker is gone: try again a little later.
                for _ in 0..10 {
                    if worker.stop.load(Ordering::Relaxed) {
                        return;
                    }
                    thread::sleep(Duration::from_millis(100));
                }
            }
        });
        Self(shared)
    }

    /// Remembers another output, for when the meter has to start again. `connect` moves the one that runs.
    pub fn follow(&self, sink: &str) {
        if let Ok(mut name) = self.0.sink.lock() {
            sink.clone_into(&mut name);
        }
    }

    /// Whether there is sound right now, and not only silence.
    pub fn hears(&self) -> bool {
        self.0.tape.lock().is_ok_and(|tape| tape.loud.is_some_and(|at| at.elapsed() < SILENT))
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

/// Follows the sound for the screen. Sound arrives in blocks and the screen draws at its own pace; showing each block
/// when it lands makes the wave stutter. So a play head moves over the tape at an even speed, just far enough behind
/// that there is always sound under it.
#[derive(Default)]
pub struct PlayHead {
    analyzer: Analyzer,
    position: f64,
    before: Option<Instant>,
}

impl PlayHead {
    /// What the speaker plays at `now`; `None` while it is silent.
    pub fn levels(&mut self, meter: &Meter, now: Instant) -> Option<Levels> {
        let samples = {
            let tape = meter.0.tape.lock().ok()?;
            let position = self.advance(&tape, now)?;
            tape.until(position)
        };
        Some(self.analyzer.levels(&samples))
    }

    fn advance(&mut self, tape: &Tape, now: Instant) -> Option<u64> {
        let rate = RATE as f64;
        let age = now.saturating_duration_since(tape.at?);
        if age > SILENT {
            self.before = None;
            return None;
        }
        // Where the sound is by now if it kept flowing evenly since the last block, less one block and 8 ms to spare.
        let flowing = tape.end as f64 + (age.as_secs_f64() * rate).min(tape.block);
        let goal = flowing - tape.block - rate * 0.008;
        let passed = self.before.replace(now).map(|before| now.saturating_duration_since(before).as_secs_f64());
        self.position = match passed {
            // Close by: keep an even pace and lean towards the goal. Far off, as after the window was hidden: go there.
            Some(passed) if (goal - self.position - passed * rate).abs() < rate * 0.1 => {
                let even = self.position + passed * rate;
                even + (goal - even) * (passed * 3.0).min(1.0)
            }
            _ => goal,
        };
        Some(self.position.max(0.0).min(tape.end as f64) as u64)
    }
}

/// How the wave moves. A kick lifts the levels by half the graph from one frame to the next, and the eye takes that for a
/// stutter at any frame rate. So each point hangs on a spring that never swings past its goal: it follows a hit within
/// a tenth of a second, and sinks back more slowly.
pub struct Motion {
    height: Levels,
    speed: Levels,
}

/// How stiff the spring is on the way up and on the way down, per second.
const UP: f32 = 38.0;
const DOWN: f32 = 14.0;
/// Below this a point lies on the ground.
const STILL: f32 = 0.004;

impl Default for Motion {
    fn default() -> Self {
        Self { height: [0.0; POINTS], speed: [0.0; POINTS] }
    }
}

impl Motion {
    pub fn height(&self) -> &Levels {
        &self.height
    }

    pub fn at_rest(&self) -> bool {
        self.height == [0.0; POINTS]
    }

    /// Moves every point towards `goal` for the time that has `passed`.
    pub fn follow(&mut self, goal: &Levels, passed: Duration) {
        // After a pause there is nothing to be smooth about.
        let passed = passed.as_secs_f32().min(0.1);
        // Short steps keep the spring true at any frame rate.
        let steps = (passed / 0.004).ceil().max(1.0);
        let time = passed / steps;
        for ((height, speed), goal) in self.height.iter_mut().zip(&mut self.speed).zip(goal) {
            for _ in 0..steps as usize {
                let stiff = if goal > height { UP } else { DOWN };
                *speed += (stiff * stiff * (goal - *height) - 2.0 * stiff * *speed) * time;
                *height = (*height + *speed * time).clamp(0.0, 1.0);
            }
            if *goal == 0.0 && *height < STILL {
                (*height, *speed) = (0.0, 0.0);
            }
        }
    }
}

fn listen(shared: &Shared) {
    let name = meter_name();
    // "Internal" keeps this out of the desktop's list of recording apps: it is a level meter, not a recording. "Passive"
    // lets the speaker sleep while nothing plays; passive links alone do not.
    let props = format!(
        "{{ media.class = \"Stream/Input/Audio/Internal\" node.passive = true node.name = {name} \
         node.description = \"Boomlet wave\" }}"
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
    for _ in 0..60 {
        let sink = shared.sink.lock().map(|name| name.clone()).unwrap_or_default();
        if shared.stop.load(Ordering::Relaxed) || connect(&sink, &[]) {
            break;
        }
        thread::sleep(Duration::from_millis(50));
    }

    // Two 32-bit samples a frame; a read may end in the middle of one.
    const FRAME: usize = 8;
    let (mut bytes, mut have) = ([0u8; 16_384 * FRAME / 4], 0);
    // Stop is asked before each read: without links nothing arrives, and a read would wait for ever.
    while !shared.stop.load(Ordering::Relaxed) {
        match audio.read(&mut bytes[have..]) {
            Ok(0) | Err(_) => break,
            Ok(new) => have += new,
        }
        let whole = have - have % FRAME;
        let sample = |b: &[u8]| f32::from_le_bytes([b[0], b[1], b[2], b[3]]);
        let mono = bytes[..whole].chunks_exact(FRAME).map(|frame| 0.5 * (sample(&frame[..4]) + sample(&frame[4..])));
        if let Ok(mut tape) = shared.tape.lock() {
            tape.add(mono, Instant::now());
        }
        bytes.copy_within(whole..have, 0);
        have -= whole;
    }
    if let Some(mut child) = shared.child.lock().ok().and_then(|mut c| c.take()) {
        let _ = child.kill();
        let _ = child.wait();
    }
}

/// The name of this program's meter in PipeWire.
pub fn meter_name() -> String {
    format!("boomlet_meter_{}", std::process::id())
}

/// Links what an output plays to the meter, and takes away the links in `stale`. Returns whether both sides are linked.
pub fn connect(sink: &str, stale: &[u64]) -> bool {
    let tool = |args: &[&str]| Command::new("pw-link").env("LC_ALL", "C").args(args).output();
    for link in stale {
        let _ = tool(&["-d", &link.to_string()]);
    }
    let Ok(list) = tool(&["-o"]) else { return false };
    let list = String::from_utf8_lossy(&list.stdout).into_owned();
    // Most outputs have a left and a right side. A headset in a call has one, which then is both.
    let start = format!("{sink}:monitor_");
    let mut sides = list.lines().map(str::trim).filter(|port| port.starts_with(&start));
    let Some(left) = sides.next() else { return false };
    let right = sides.next().unwrap_or(left);
    let link = |from: &str, side: &str| {
        let done = tool(&["-P", from, &format!("{}:input_{side}", meter_name())]);
        // A side that was linked before is refused, and is just as good.
        done.is_ok_and(|d| d.status.success() || String::from_utf8_lossy(&d.stderr).contains("File exists"))
    };
    let (left, right) = (link(left, "FL"), link(right, "FR"));
    left && right
}

/// Moves the running meter to the output that plays, if it is not there.
pub fn mend(status: &pipewire::Status) {
    if let Some(output) = status.output.as_ref().filter(|_| status.meter.cut_off || !status.meter.stale.is_empty()) {
        connect(&output.sink, &status.meter.stale);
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

    fn run(motion: &mut Motion, goal: f32, frames: u32, rate: u32) -> Vec<f32> {
        let step = |_| {
            motion.follow(&[goal; POINTS], Duration::from_secs(1) / rate);
            motion.height()[0]
        };
        (0..frames).map(step).collect()
    }

    #[test]
    fn a_hit_lifts_the_wave_quickly_but_never_in_one_jump() {
        let mut motion = Motion::default();
        let up = run(&mut motion, 1.0, 60, 60);
        let mut before = 0.0;
        for height in &up {
            assert!(*height >= before && *height <= 1.0, "it wavers: {up:?}");
            assert!(height - before < 0.25, "a jump of {} in one frame", height - before);
            before = *height;
        }
        assert!(up[5] > 0.85, "slow: {} after a tenth of a second", up[5]);
        let down = run(&mut motion, 0.0, 60, 60);
        assert!(down.windows(2).all(|w| w[1] <= w[0]), "{down:?}");
        assert!(motion.at_rest(), "{} is left after a second", down[59]);
    }

    #[test]
    fn it_moves_the_same_at_any_frame_rate() {
        let after = |rate: u32| *run(&mut Motion::default(), 0.8, rate / 10, rate).last().unwrap();
        for rate in [30, 60, 120, 240] {
            assert!((after(rate) - after(1000)).abs() < 0.03, "{rate}: {} and {}", after(rate), after(1000));
        }
    }

    /// Blocks that arrive unevenly still give an even wave: at 60 frames a second the head moves 800 samples each time.
    #[test]
    fn the_play_head_moves_evenly() {
        let (start, mut tape, mut head) = (Instant::now(), Tape::default(), PlayHead::default());
        let ms = |t: f64| start + Duration::from_secs_f64(t / 1000.0);
        let (mut arrived, mut before, mut steps) = (0u32, None, Vec::new());
        for frame in 0..240 {
            let now = f64::from(frame) * 1000.0 / 60.0;
            // A block of 1024 every 21.3 ms, up to 6 ms late.
            while f64::from(arrived + 1) * 21.333 + f64::from(arrived * 7 % 13) * 0.5 <= now {
                arrived += 1;
                let at = f64::from(arrived) * 21.333 + f64::from((arrived - 1) * 7 % 13) * 0.5;
                tape.add(vec![0.0; 1024].into_iter(), ms(at));
            }
            let Some(position) = head.advance(&tape, ms(now)) else { continue };
            assert!(position <= tape.end);
            if let (Some(before), true) = (before.replace(position), frame > 60) {
                steps.push(position - before);
            }
        }
        assert!(steps.iter().all(|s| (700..=900).contains(s)), "{steps:?}");
    }

    #[test]
    fn a_hidden_window_comes_back_to_the_present() {
        let (start, mut tape, mut head) = (Instant::now(), Tape::default(), PlayHead::default());
        tape.add(vec![0.0; 1024].into_iter(), start);
        head.advance(&tape, start);
        tape.add(vec![0.0; 8000].into_iter(), start + Duration::from_secs(20));
        tape.end += 48_000 * 20;
        let position = head.advance(&tape, start + Duration::from_secs(20)).unwrap();
        assert!(tape.end - position < 9_000, "{} behind", tape.end - position);
        assert_eq!(head.advance(&tape, start + Duration::from_secs(21)), None);
    }

    #[test]
    fn levels_stay_between_nothing_and_full() {
        assert_eq!(Analyzer::default().levels(&vec![0.0; SIZE]), [0.0; POINTS]);
        assert_eq!(Analyzer::default().levels(&[0.5; 100]), [0.0; POINTS]);
        assert!(Analyzer::default().levels(&tone(100.0, 1.0)).iter().all(|l| (0.0..=1.0).contains(l)));
    }
}
