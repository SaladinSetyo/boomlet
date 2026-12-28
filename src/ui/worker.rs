//! Everything slow, on its own thread: talking to PipeWire and writing the settings file.

use boomlet::pipewire::{self, Error, Status};
use boomlet::settings::Settings;
use boomlet::spectrum;
use boomlet::store;
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::thread::{spawn, JoinHandle};
use std::time::{Duration, Instant};

pub enum Job {
    Apply(Settings),
    Enable(bool),
    /// Sets the effect up if needed, and starts it.
    Start,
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

fn work(queue: &Receiver<Job>, events: &async_channel::Sender<Event>) {
    let tell = |event| {
        let _ = events.send_blocking(event);
    };
    let look = || match pipewire::status() {
        Ok(status) => {
            if status.meter_cut_off {
                spectrum::connect();
            }
            tell(Event::Status(status));
        }
        Err(_) => tell(Event::Lost),
    };
    let save = |unsaved: &mut Option<(Settings, Instant)>| {
        if let Some((settings, _)) = unsaved.take() {
            if let Err(error) = store::save(&settings) {
                tell(Event::Failed(error));
            }
        }
    };
    let mut unsaved: Option<(Settings, Instant)> = None;
    let (mut watching, mut looked) = (true, Instant::now());
    look();
    loop {
        let wait = unsaved.as_ref().map_or(LOOK_EVERY, |(_, at)| SAVE_AFTER.saturating_sub(at.elapsed()));
        let first = match queue.recv_timeout(wait) {
            Ok(job) => Some(job),
            Err(RecvTimeoutError::Timeout) => None,
            Err(RecvTimeoutError::Disconnected) => Some(Job::Quit),
        };
        // While a slider moves, only its newest position matters.
        let (mut newest, mut quit) = (None, false);
        for job in first.into_iter().chain(queue.try_iter()) {
            match job {
                Job::Apply(settings) => newest = Some(settings),
                Job::Enable(on) => {
                    let done =
                        pipewire::status().and_then(|s| pipewire::set_enabled(s.node.ok_or(Error::NotLoaded)?, on));
                    if let Err(error) = done {
                        tell(Event::Failed(error));
                    }
                    tell(Event::Switched);
                    look();
                }
                Job::Start => {
                    let known = store::load();
                    let ready = if known.is_some() { Ok(()) } else { store::save(&Settings::default()) };
                    if let Err(error) = ready.and_then(|()| pipewire::start_service()) {
                        tell(Event::Failed(error));
                    }
                    std::thread::sleep(Duration::from_millis(800));
                    look();
                }
                Job::Watch(on) => {
                    if on && !watching {
                        look();
                    }
                    watching = on;
                }
                Job::Quit => quit = true,
            }
        }
        if let Some(settings) = newest {
            unsaved = Some((settings, Instant::now()));
            match pipewire::status().map(|status| pipewire::apply(&status, &settings)) {
                // Not running is shown in the window already, and the change is still saved for when it is.
                Ok(Ok(()) | Err(Error::NotLoaded)) => {}
                Ok(Err(error)) => tell(Event::Failed(error)),
                Err(_) => tell(Event::Lost),
            }
        }
        if quit || unsaved.as_ref().is_some_and(|(_, at)| at.elapsed() >= SAVE_AFTER) {
            save(&mut unsaved);
        }
        if quit {
            return;
        }
        if watching && looked.elapsed() >= LOOK_EVERY {
            looked = Instant::now();
            look();
        }
    }
}
