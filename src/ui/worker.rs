//! Everything slow, on its own thread: talking to PipeWire and writing the settings file.

use boomlet::device::Device;
use boomlet::pipewire::{self, Error, Status};
use boomlet::settings::Settings;
use boomlet::spectrum;
use boomlet::store;
use std::cell::RefCell;
use std::collections::HashSet;
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::thread::{spawn, JoinHandle};
use std::time::{Duration, Instant};

pub enum Job {
    Apply(Device, Settings),
    Enable(Device, bool),
    /// Sets the effect up with these settings if it is new, and starts it.
    Start(Device, Settings),
    /// Takes the effect away from an output.
    Forget(Device),
    /// Sends the sound to an output.
    Choose(Device),
    Volume(Device, u32),
    Mute(Device, bool),
    Codec(Device, String),
    /// Whether someone has the menu with the volume open, and looks closely.
    Hurry(bool),
    /// Whether the window can be seen; nobody needs a fresh status otherwise.
    Watch(bool),
    Quit,
}

pub enum Event {
    Status(Status),
    /// An `Enable` is done; every status after this one knows about it.
    Switched,
    Failed(Error),
    /// PipeWire does not answer.
    Lost,
}

const LOOK_EVERY: Duration = Duration::from_secs(2);
const LOOK_CLOSELY: Duration = Duration::from_millis(500);
/// A slider that rests this long is saved.
const SAVE_AFTER: Duration = Duration::from_millis(400);

pub struct Worker {
    jobs: Sender<Job>,
    thread: Option<JoinHandle<()>>,
}

impl Worker {
    pub fn start(events: async_channel::Sender<Event>) -> Self {
        let (jobs, queue) = channel();
        Self { jobs, thread: Some(spawn(move || work(&queue, &events))) }
    }

    pub fn send(&self, job: Job) {
        let _ = self.jobs.send(job);
    }

    /// Finishes what is waiting, the last save included.
    pub fn finish(&mut self) {
        self.send(Job::Quit);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// Starts an effect again that an older Boomlet wrote, with the same settings. Sound pauses for a moment, once; if that
/// does not help, it is left alone. Returns whether it did something.
fn renew(status: &Status, done: &mut HashSet<String>) -> bool {
    let (Some(device), Some(effect)) = (&status.output, &status.effect) else { return false };
    let Some(settings) = store::load(device).filter(|settings| effect.is_behind(settings)) else { return false };
    if !done.insert(device.sink.clone()) || store::save(device, &settings).is_err() {
        return false;
    }
    let started = pipewire::start_service().is_ok();
    std::thread::sleep(Duration::from_millis(800));
    started
}

fn work(queue: &Receiver<Job>, events: &async_channel::Sender<Event>) {
    let tell = |event| {
        let _ = events.send_blocking(event);
    };
    let renewed = RefCell::new(HashSet::new());
    // `settled` means that no change is waiting to be saved, so the file can be written again.
    let look = |settled: bool| match pipewire::status() {
        Ok(mut status) => {
            if settled && renew(&status, &mut renewed.borrow_mut()) {
                status = pipewire::status().unwrap_or(status);
            }
            spectrum::mend(&status);
            tell(Event::Status(status));
        }
        Err(_) => tell(Event::Lost),
    };
    let save = |unsaved: &mut Option<(Device, Settings, Instant)>| {
        if let Some((device, settings, _)) = unsaved.take() {
            if let Err(error) = store::save(&device, &settings) {
                tell(Event::Failed(error));
            }
        }
    };
    let restart = |ready: Result<(), Error>| {
        if let Err(error) = ready.and_then(|()| pipewire::start_service()) {
            tell(Event::Failed(error));
        }
        std::thread::sleep(Duration::from_millis(800));
        look(false);
    };
    // Something the menu asked for: the window hears at once how it went.
    let did = |result: Result<(), Error>| {
        if let Err(error) = result {
            tell(Event::Failed(error));
        }
        std::thread::sleep(Duration::from_millis(150));
        look(false);
    };
    let mut unsaved: Option<(Device, Settings, Instant)> = None;
    let (mut watching, mut looked) = (true, Instant::now());
    let mut look_every = LOOK_EVERY;
    look(true);
    loop {
        let wait = unsaved.as_ref().map_or(look_every, |(.., at)| SAVE_AFTER.saturating_sub(at.elapsed()));
        let first = match queue.recv_timeout(wait) {
            Ok(job) => Some(job),
            Err(RecvTimeoutError::Timeout) => None,
            Err(RecvTimeoutError::Disconnected) => Some(Job::Quit),
        };
        // While a slider moves, only its newest position matters.
        let (mut newest, mut volume, mut quit) = (None, None, false);
        for job in first.into_iter().chain(queue.try_iter()) {
            match job {
                Job::Apply(device, settings) => newest = Some((device, settings)),
                Job::Enable(device, on) => {
                    if let Err(error) = pipewire::effect(&device).and_then(|e| pipewire::set_enabled(e.node, on)) {
                        tell(Event::Failed(error));
                    }
                    tell(Event::Switched);
                    look(false);
                }
                Job::Start(device, settings) => {
                    save(&mut unsaved);
                    // What is saved counts. It is written again, because the file may be from an older version.
                    restart(store::save(&device, &store::load(&device).unwrap_or(settings)));
                }
                Job::Forget(device) => {
                    // What was changed a moment ago must not bring the file back.
                    unsaved = unsaved.filter(|(changed, ..)| changed.sink != device.sink);
                    newest = newest.filter(|(changed, _)| changed.sink != device.sink);
                    restart(store::forget(&device));
                }
                Job::Volume(device, percent) => volume = Some((device, percent)),
                Job::Mute(device, on) => did(pipewire::set_muted(&device, on)),
                Job::Choose(device) => {
                    // The last change belongs to the output it was made on.
                    save(&mut unsaved);
                    did(pipewire::choose(&device));
                }
                Job::Codec(device, name) => did(pipewire::set_codec(&device, &name)),
                Job::Hurry(on) => look_every = if on { LOOK_CLOSELY } else { LOOK_EVERY },
                Job::Watch(on) => {
                    if on && !watching {
                        look(unsaved.is_none());
                    }
                    watching = on;
                }
                Job::Quit => quit = true,
            }
        }
        if let Some((device, percent)) = volume {
            if let Err(error) = pipewire::set_volume(&device, percent) {
                tell(Event::Failed(error));
            }
        }
        if let Some((device, settings)) = newest {
            // Sound moved to another output right after a change: that change is saved first.
            if unsaved.as_ref().is_some_and(|(changed, ..)| changed.sink != device.sink) {
                save(&mut unsaved);
            }
            // The wait before saving starts here, however long PipeWire takes. A late save could undo a newer change that
            // the terminal has made in the meantime.
            let changed = Instant::now();
            match pipewire::effect(&device).map(|effect| pipewire::apply(&effect, &settings)) {
                // Not running is shown in the window already, and the change is still saved for when it is.
                Ok(Ok(())) | Err(Error::NotLoaded) => {}
                Ok(Err(error)) => tell(Event::Failed(error)),
                Err(_) => tell(Event::Lost),
            }
            unsaved = Some((device, settings, changed));
        }
        if quit || unsaved.as_ref().is_some_and(|(.., at)| at.elapsed() >= SAVE_AFTER) {
            save(&mut unsaved);
        }
        if quit {
            return;
        }
        if watching && looked.elapsed() >= look_every {
            looked = Instant::now();
            look(unsaved.is_none());
        }
    }
}
