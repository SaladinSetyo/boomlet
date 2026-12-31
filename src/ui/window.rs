use super::eq_view::EqView;
use super::worker::{Event, Job, Worker};
use super::APP_ID;
use crate::cli::explain;
use crate::i18n::{device_name, fill, gettext, preset_name};
use adw::prelude::*;
use boomlet::device::{Device, Kind};
use boomlet::pipewire::Status;
use boomlet::preset::{self, BadName, BuiltIn, Preset};
use boomlet::settings::Settings;
use boomlet::spectrum::{Meter, Motion, PlayHead, POINTS};
use boomlet::store;
use gtk::{gio, glib};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::{Duration, Instant};

/// The wave is drawn with the screen, up to about 60 times a second; a 120 Hz screen skips every other frame. In GNOME's
/// power saver mode it is half of that.
const FRAME: Duration = Duration::from_millis(13);
const FRAME_SAVING: Duration = Duration::from_millis(29);
/// How often a resting wave looks whether there is sound again.
const LISTEN: Duration = Duration::from_millis(80);
/// After this long without a change by hand, the file is right and the window follows it.
const HAND_RESTS: Duration = Duration::from_millis(1500);
/// The three presets with a place of their own; Flat sits with the saved ones.
const SCENES: [BuiltIn; 3] = [BuiltIn::Music, BuiltIn::Film, BuiltIn::Podcast];

pub struct Window {
    window: adw::ApplicationWindow,
    toasts: adw::ToastOverlay,
    banner: adw::Banner,
    content: gtk::Box,
    panels: [gtk::Box; 2],
    switch: gtk::Switch,
    device_button: gtk::MenuButton,
    device_icon: gtk::Image,
    device_label: gtk::Label,
    scenes: adw::ToggleGroup,
    presets_button: gtk::MenuButton,
    presets_name: gtk::Label,
    eq: EqView,
    levels: [(gtk::Scale, gtk::Label); 4],
    /// The fourth level, which only outputs other than the laptop's speaker have.
    space: gtk::Box,
    reset: gtk::Button,
    note: gtk::Label,

    /// The output this window is about: the one that plays, or played last.
    device: RefCell<Device>,
    /// Whether Boomlet shapes that output, or can without asking.
    set_up: Cell<bool>,
    settings: Cell<Settings>,
    own: RefCell<Vec<Preset>>,
    status: RefCell<Option<Status>>,
    /// Set while the window shows something new, so its own controls do not report it back as a change by hand.
    showing: Cell<bool>,
    changed_at: Cell<Option<Instant>>,
    rereading: Cell<bool>,
    /// Clicks on the switch that PipeWire has not heard of yet.
    switching: Cell<u32>,
    worker: RefCell<Worker>,
    meter: RefCell<Option<Meter>>,
    head: RefCell<PlayHead>,
    wave: RefCell<Motion>,
    power: gio::PowerProfileMonitor,
    /// When the wave was last drawn; `None` while it rests.
    drawn: Cell<Option<Instant>>,
    watch: RefCell<Option<gio::FileMonitor>>,
}

fn label(text: &str, class: &str) -> gtk::Label {
    gtk::Label::builder().label(text).css_classes([class]).build()
}

/// Names of presets and outputs are shown as they are; an & in one is not markup.
fn toast(text: &str) -> adw::Toast {
    adw::Toast::builder().title(text).use_markup(false).build()
}

/// What the Space level does on this kind of output.
fn space_does(kind: Kind) -> String {
    match kind {
        Kind::Laptop => String::new(),
        Kind::Headphones => gettext("Space takes the sound out of your head and puts it in the room in front of you."),
        Kind::Speakers => gettext("Space makes the sound wider than the speakers are."),
    }
}

fn column(spacing: i32) -> gtk::Box {
    gtk::Box::new(gtk::Orientation::Vertical, spacing)
}

impl Window {
    pub fn new(app: &adw::Application) -> Rc<Self> {
        let (events, inbox) = async_channel::unbounded();
        // The first word from PipeWire says which output it really is.
        let device = Device::laptop();
        let known = store::load(&device);
        let settings = known.unwrap_or_default();

        let brand = gtk::Box::new(gtk::Orientation::Horizontal, 2);
        brand.append(
            &gtk::Image::builder()
                .icon_name("boomlet-mark-symbolic")
                .pixel_size(18)
                .css_classes(["brand-mark"])
                .build(),
        );
        brand.append(&label("Boomlet", "title"));
        let header = adw::HeaderBar::builder().title_widget(&brand).build();
        let menu = gio::Menu::new();
        menu.append(Some(&gettext("About Boomlet")), Some("win.about"));
        menu.append(Some(&gettext("Quit")), Some("win.quit"));
        header.pack_end(
            &gtk::MenuButton::builder()
                .icon_name("open-menu-symbolic")
                .tooltip_text(gettext("Main Menu"))
                .menu_model(&menu)
                .build(),
        );
        let device_icon = gtk::Image::new();
        let device_label = gtk::Label::builder().ellipsize(gtk::pango::EllipsizeMode::End).max_width_chars(20).build();
        let device_row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        device_row.append(&device_icon);
        device_row.append(&device_label);
        let device_button = gtk::MenuButton::builder().child(&device_row).css_classes(["flat", "device"]).build();
        header.pack_start(&device_button);
        let switch = gtk::Switch::builder()
            .active(true)
            .valign(gtk::Align::Center)
            .tooltip_text(gettext("Turn off to hear the original sound"))
            .build();
        let switch_row = gtk::Box::new(gtk::Orientation::Horizontal, 10);
        let switch_name = gtk::Label::builder().label(gettext("Effect")).mnemonic_widget(&switch).build();
        switch.update_relation(&[gtk::accessible::Relation::LabelledBy(&[switch_name.upcast_ref()])]);
        switch_row.append(&switch_name);
        switch_row.append(&switch);
        header.pack_end(&switch_row);

        let scenes = adw::ToggleGroup::builder().homogeneous(true).hexpand(true).css_classes(["scenes"]).build();
        let about = [
            gettext("Round bass, kicks that land"),
            gettext("Clear dialogue, full big scenes"),
            gettext("Voices up front, no boom"),
        ];
        let mut about_labels = Vec::new();
        for (scene, about) in SCENES.iter().zip(about) {
            let text = column(1);
            let about = gtk::Label::builder()
                .label(about)
                .css_classes(["scene-about"])
                .ellipsize(gtk::pango::EllipsizeMode::End)
                .build();
            text.append(&label(&preset_name(*scene), "scene-name"));
            text.append(&about);
            about_labels.push(about);
            let toggle = adw::Toggle::builder().name(scene.name()).child(&text).build();
            scenes.add(toggle);
        }
        let presets_name = gtk::Label::builder()
            .label(gettext("My Presets"))
            .ellipsize(gtk::pango::EllipsizeMode::End)
            .max_width_chars(16)
            .build();
        let presets_button = gtk::MenuButton::builder()
            .child(&presets_name)
            .always_show_arrow(true)
            .valign(gtk::Align::Center)
            .css_classes(["flat"])
            .build();
        let top = gtk::Box::new(gtk::Orientation::Horizontal, 10);
        top.append(&scenes);
        top.append(&presets_button);

        let eq = EqView::default();
        eq.set_vexpand(true);
        eq.update_property(&[gtk::accessible::Property::Label(&gettext("Equalizer"))]);
        let eq_panel = column(0);
        eq_panel.add_css_class("panel");
        eq.set_margin_top(6);
        eq.set_margin_bottom(4);
        eq_panel.append(&eq);

        let level_panel = gtk::Box::builder().spacing(32).homogeneous(true).css_classes(["panel", "levels"]).build();
        let mut space = column(2);
        let levels = [gettext("Kick"), gettext("Treble"), gettext("Bass"), gettext("Space")].map(|name| {
            let scale = gtk::Scale::with_range(gtk::Orientation::Horizontal, 0.0, 10.0, 1.0);
            scale.set_draw_value(false);
            scale.set_round_digits(0);
            let title =
                gtk::Label::builder().label(&name).xalign(0.0).hexpand(true).css_classes(["scene-name"]).build();
            scale.update_property(&[gtk::accessible::Property::Label(&name)]);
            let value = label("0", "level-value");
            let row = gtk::Box::new(gtk::Orientation::Horizontal, 0);
            row.append(&title);
            row.append(&value);
            let cell = column(2);
            cell.append(&row);
            cell.append(&scale);
            level_panel.append(&cell);
            space = cell;
            (scale, value)
        });
        let note = gtk::Label::builder()
            .xalign(0.0)
            .hexpand(true)
            .ellipsize(gtk::pango::EllipsizeMode::End)
            .css_classes(["dim"])
            .build();
        let reset = gtk::Button::builder().action_name("win.reset").css_classes(["flat"]).build();
        let save = gtk::Button::builder().label(gettext("Save as Preset")).action_name("win.save-preset").build();
        let bottom = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        bottom.append(&note);
        bottom.append(&reset);
        bottom.append(&save);

        let content = column(14);
        for part in
            [top.upcast_ref::<gtk::Widget>(), eq_panel.upcast_ref(), level_panel.upcast_ref(), bottom.upcast_ref()]
        {
            content.append(part);
        }
        content.set_margin_start(22);
        content.set_margin_end(22);
        content.set_margin_top(10);
        content.set_margin_bottom(20);

        let banner = adw::Banner::builder().use_markup(false).build();
        let view = adw::ToolbarView::builder().content(&content).build();
        view.add_top_bar(&header);
        view.add_top_bar(&banner);
        let toasts = adw::ToastOverlay::new();
        toasts.set_child(Some(&view));
        let window = adw::ApplicationWindow::builder()
            .application(app)
            .title("Boomlet")
            .icon_name(APP_ID)
            .content(&toasts)
            .default_width(900)
            .default_height(720)
            .width_request(600)
            .height_request(560)
            .build();
        // The short descriptions are the first to go when the window is narrow.
        let narrow = adw::BreakpointCondition::new_length(
            adw::BreakpointConditionLengthType::MaxWidth,
            780.0,
            adw::LengthUnit::Sp,
        );
        let breakpoint = adw::Breakpoint::new(narrow);
        for about in &about_labels {
            breakpoint.add_setter(about, "visible", Some(&false.to_value()));
        }
        window.add_breakpoint(breakpoint);

        let this = Rc::new(Self {
            window,
            toasts,
            banner,
            content,
            panels: [eq_panel, level_panel],
            switch,
            device_button,
            device_icon,
            device_label,
            scenes,
            presets_button,
            presets_name,
            eq,
            levels,
            space,
            reset,
            note,
            device: RefCell::new(device),
            set_up: Cell::new(known.is_some()),
            settings: Cell::new(settings),
            own: RefCell::new(store::load_presets()),
            status: RefCell::new(None),
            showing: Cell::new(false),
            changed_at: Cell::new(None),
            rereading: Cell::new(false),
            switching: Cell::new(0),
            worker: RefCell::new(Worker::start(events)),
            meter: RefCell::new(None),
            head: RefCell::default(),
            wave: RefCell::default(),
            power: gio::PowerProfileMonitor::get_default(),
            drawn: Cell::new(None),
            watch: RefCell::new(None),
        });
        this.connect(app);
        this.listen(inbox);
        this.follow_file();
        this.follow_sound();
        this.show_device();
        this.show_settings();
        this
    }

    pub fn present(&self) {
        self.window.present();
    }

    /// Stops the wave and saves what is waiting.
    pub fn finish(&self) {
        self.meter.replace(None);
        self.worker.borrow_mut().finish();
    }

    fn connect(self: &Rc<Self>, app: &adw::Application) {
        self.eq.connect_changed(glib::clone!(
            #[weak(rename_to = this)]
            self,
            move |index, gain| {
                let now = this.settings.get();
                let mut gains = now.heard_gains();
                gains[index] = gain;
                this.change(Settings { eq: true, gains, ..now });
            }
        ));
        for (i, (scale, _)) in self.levels.iter().enumerate() {
            scale.connect_value_changed(glib::clone!(
                #[weak(rename_to = this)]
                self,
                move |scale| {
                    let (mut next, value) = (this.settings.get(), scale.value().round() as u8);
                    *[&mut next.kick, &mut next.treble, &mut next.bass, &mut next.space][i] = value;
                    if !this.showing.get() && next != this.settings.get() {
                        this.change(next);
                    }
                }
            ));
        }
        self.scenes.connect_active_name_notify(glib::clone!(
            #[weak(rename_to = this)]
            self,
            move |group| {
                let chosen = SCENES.iter().find(|s| group.active_name().is_some_and(|name| name == s.name()));
                if let (false, Some(scene)) = (this.showing.get(), chosen) {
                    this.change(scene.settings(this.settings.get().kind));
                }
            }
        ));
        self.switch.connect_active_notify(glib::clone!(
            #[weak(rename_to = this)]
            self,
            move |switch| {
                if !this.showing.get() {
                    this.switching.set(this.switching.get() + 1);
                    this.worker.borrow().send(Job::Enable(this.device.borrow().clone(), switch.is_active()));
                }
            }
        ));
        self.banner.connect_button_clicked(glib::clone!(
            #[weak(rename_to = this)]
            self,
            move |banner| {
                banner.set_sensitive(false);
                this.worker.borrow().send(Job::Start(this.device.borrow().clone(), this.settings.get()));
            }
        ));
        self.presets_button.set_create_popup_func(glib::clone!(
            #[weak(rename_to = this)]
            self,
            move |button| button.set_popover(Some(&this.presets_popover()))
        ));
        self.device_button.set_create_popup_func(glib::clone!(
            #[weak(rename_to = this)]
            self,
            move |button| button.set_popover(Some(&this.device_popover()))
        ));

        let action = |name: &str, keys: &[&str], call: fn(&Rc<Self>)| {
            let action = gio::SimpleAction::new(name, None);
            action.connect_activate(glib::clone!(
                #[weak(rename_to = this)]
                self,
                move |_, _| call(&this)
            ));
            self.window.add_action(&action);
            app.set_accels_for_action(&format!("win.{name}"), keys);
        };
        action("reset", &["<Control>r"], |this| this.change(Settings::start(this.settings.get().kind)));
        action("save-preset", &["<Control>s"], Self::ask_preset_name);
        action("about", &[], Self::show_about);
        action("quit", &["<Control>q", "<Control>w"], |this| this.window.close());
    }

    /// A change by hand: shown, heard and saved.
    fn change(&self, next: Settings) {
        // Keys reach this even while the controls are greyed out, and a list of presets may be older than the output.
        if !self.set_up.get() || (next.kind == Kind::Laptop) != self.device.borrow().is_laptop() {
            return;
        }
        self.settings.set(next);
        self.changed_at.set(Some(Instant::now()));
        self.show_settings();
        self.worker.borrow().send(Job::Apply(self.device.borrow().clone(), next));
    }

    /// Turns the window to another output, with the sound that output has.
    fn turn_to(self: &Rc<Self>, device: Device) {
        for button in [&self.presets_button, &self.device_button] {
            button.popdown();
        }
        self.settings.set(store::load(&device).unwrap_or(Settings::start(device.kind)));
        self.changed_at.set(None);
        if let Some(meter) = self.meter.borrow().as_ref() {
            meter.follow(&device.sink);
        }
        self.device.replace(device);
        self.follow_file();
        self.show_device();
        self.show_settings();
    }

    fn show_device(&self) {
        let device = self.device.borrow();
        let name = device_name(&device);
        self.device_label.set_label(&name);
        self.device_button.set_tooltip_text(Some(&name));
        self.device_button.update_property(&[gtk::accessible::Property::Label(&fill("Output: {}", &name))]);
        // There is nothing to choose for the laptop's own speaker, so there the button is only a label.
        let choices = !device.is_laptop();
        self.device_button.set_can_target(choices);
        self.device_button.set_can_focus(choices);
        self.device_button.set_always_show_arrow(choices);
        self.space.set_visible(choices);
        self.reset.set_label(&if choices { gettext("Reset to Flat") } else { gettext("Reset to Music") });
    }

    fn show_settings(&self) {
        let settings = self.settings.get();
        self.showing.set(true);
        self.eq.show_gains(settings.heard_gains());
        let kind = settings.kind;
        self.device_icon.set_icon_name(Some(match kind {
            Kind::Laptop => "computer-symbolic",
            Kind::Headphones => "audio-headphones-symbolic",
            Kind::Speakers => "audio-speakers-symbolic",
        }));
        self.space.set_tooltip_text(Some(&space_does(kind)));
        let levels = [settings.kick, settings.treble, settings.bass, settings.space];
        for ((scale, value), level) in self.levels.iter().zip(levels) {
            scale.set_value(level.into());
            value.set_label(&level.to_string());
        }
        let own = self.own.borrow();
        let name = preset::matching(&settings, &own);
        let scene = SCENES.iter().find(|s| Some(s.name()) == name.as_deref());
        self.scenes.set_active_name(scene.map(|s| s.name()));
        // Outside the three scenes, the button carries the name of what plays.
        let label = match (&name, scene) {
            (Some(name), None) if name == BuiltIn::Flat.name() => preset_name(BuiltIn::Flat),
            (Some(name), None) => name.clone(),
            _ => gettext("My Presets"),
        };
        self.presets_name.set_label(&label);
        self.presets_button.update_property(&[gtk::accessible::Property::Label(&label)]);
        self.window.action_set_enabled("win.save-preset", name.is_none());
        self.showing.set(false);
        drop(own);
        self.show_note();
    }

    fn show_note(&self) {
        let own_sound = preset::matching(&self.settings.get(), &self.own.borrow()).is_none();
        let status = self.status.borrow();
        let device = self.device.borrow();
        let text = match status.as_ref().map(|s| &s.effect) {
            Some(None) => String::new(),
            Some(Some(effect)) if !effect.enabled => gettext("Off: this is the original sound"),
            _ if own_sound => gettext("Your own sound, not saved as a preset yet"),
            _ if device.is_laptop() => gettext("Shaping the laptop speaker"),
            _ if self.settings.get().is_untouched() => fill("{} plays as it is", &device.label),
            _ => fill("Shaping {}", &device.label),
        };
        self.note.set_label(&text);
    }

    fn show_status(self: &Rc<Self>, status: Status) {
        if let Some(output) = &status.output {
            let shown = self.device.borrow().clone();
            if shown.sink != output.sink {
                self.turn_to(output.clone());
            } else if shown != *output {
                self.device.replace(output.clone());
                self.show_device();
            }
        }
        let device = self.device.borrow().clone();
        let here = status.output.is_some() && device.is_laptop();
        self.set_up.set(here || status.effect.is_some() || store::load(&device).is_some());
        let (title, button) = match &status.effect {
            Some(_) => (String::new(), None),
            None if status.output.is_none() && !self.set_up.get() => {
                (gettext("There is nothing to play sound on."), None)
            }
            None if self.set_up.get() => (gettext("The effect is not running."), Some(gettext("Start Effect"))),
            None => (
                fill("Boomlet does not shape {} yet. Sound pauses for a moment while it is set up.", &device.label),
                Some(gettext("Set Up")),
            ),
        };
        self.banner.set_sensitive(true);
        self.banner.set_title(&title);
        self.banner.set_button_label(button.as_deref());
        self.banner.set_revealed(!title.is_empty());
        self.content.set_sensitive(self.set_up.get());
        self.switch.set_sensitive(status.effect.is_some());
        let enabled = status.effect.as_ref().is_some_and(|e| e.enabled);
        for panel in &self.panels {
            // What cannot be used yet is pale already.
            if enabled || !self.set_up.get() {
                panel.remove_css_class("waiting");
            } else {
                panel.add_css_class("waiting");
            }
        }
        // Setting a switch stops it in the middle of its slide and loses the click, even when nothing changes. So it is
        // left alone unless it is wrong, and while a click is still on its way to PipeWire.
        if self.switching.get() == 0 && self.switch.is_active() != enabled {
            self.showing.set(true);
            self.switch.set_active(enabled);
            self.showing.set(false);
        }
        self.status.replace(Some(status));
        self.show_note();
    }

    fn show_lost(&self) {
        self.banner.set_title(&gettext("PipeWire is not running, so nothing can be heard or changed."));
        self.banner.set_button_label(None);
        self.banner.set_revealed(true);
        self.switch.set_sensitive(false);
        self.panels.iter().for_each(|panel| panel.add_css_class("waiting"));
        self.note.set_label("");
    }

    fn listen(self: &Rc<Self>, inbox: async_channel::Receiver<Event>) {
        glib::spawn_future_local(glib::clone!(
            #[weak(rename_to = this)]
            self,
            async move {
                while let Ok(event) = inbox.recv().await {
                    match event {
                        Event::Status(status) => this.show_status(status),
                        Event::Switched => this.switching.set(this.switching.get().saturating_sub(1)),
                        Event::Lost => this.show_lost(),
                        Event::Failed(error) => {
                            this.banner.set_sensitive(true);
                            this.toasts.add_toast(toast(&explain(&error)));
                        }
                    }
                }
            }
        ));
    }

    /// The terminal command writes the same file; what it changes shows up here.
    fn follow_file(self: &Rc<Self>) {
        let file = gio::File::for_path(store::effect_file(&self.device.borrow()));
        let Ok(monitor) = file.monitor_file(gio::FileMonitorFlags::WATCH_MOVES, gio::Cancellable::NONE) else { return };
        monitor.connect_changed(glib::clone!(
            #[weak(rename_to = this)]
            self,
            move |_, _, _, _| this.read_file()
        ));
        self.watch.replace(Some(monitor));
    }

    fn read_file(self: &Rc<Self>) {
        // Our own save echoes back, and a hand on a slider is newer than the file. So wait until the hand has rested,
        // then look again: the terminal may have written in the meantime.
        let rested = self.changed_at.get().map_or(HAND_RESTS, |at| at.elapsed());
        if rested < HAND_RESTS {
            if !self.rereading.replace(true) {
                let again = glib::clone!(
                    #[weak(rename_to = this)]
                    self,
                    move || {
                        this.rereading.set(false);
                        this.read_file();
                    }
                );
                glib::timeout_add_local_once(HAND_RESTS - rested + LISTEN, again);
            }
            return;
        }
        if let Some(settings) = store::load(&self.device.borrow()).filter(|s| *s != self.settings.get()) {
            self.settings.set(settings);
            self.show_settings();
        }
    }

    /// Starts the wave, and tells the worker whether anyone can see the window.
    fn follow_sound(self: &Rc<Self>) {
        let look = glib::clone!(
            #[weak(rename_to = this)]
            self,
            move || {
                this.worker.borrow().send(Job::Watch(this.window.is_mapped() && !this.window.is_suspended()));
            }
        );
        self.window.connect_map({
            let look = look.clone();
            move |_| look()
        });
        self.window.connect_unmap({
            let look = look.clone();
            move |_| look()
        });
        self.window.connect_suspended_notify(move |_| look());

        self.meter.replace(Some(Meter::start(&self.device.borrow().sink)));
        glib::timeout_add_local(
            LISTEN,
            glib::clone!(
                #[weak(rename_to = this)]
                self,
                #[upgrade_or]
                glib::ControlFlow::Break,
                move || {
                    this.wake_wave();
                    glib::ControlFlow::Continue
                }
            ),
        );
    }

    /// Sets the wave moving when there is sound. While it moves it follows the screen, which stops by itself when the
    /// window is hidden; while it rests, the screen is left alone and nothing is drawn.
    fn wake_wave(self: &Rc<Self>) {
        let wanted = self.window.settings().is_gtk_enable_animations();
        if self.drawn.get().is_some() || !wanted || !self.meter.borrow().as_ref().is_some_and(Meter::hears) {
            return;
        }
        self.drawn.set(Some(Instant::now() - FRAME));
        self.eq.add_tick_callback(glib::clone!(
            #[weak(rename_to = this)]
            self,
            #[upgrade_or]
            glib::ControlFlow::Break,
            move |_, clock| {
                // The moment this frame will be seen, which is steadier than the moment this runs.
                let ahead = (clock.frame_time() - glib::monotonic_time()).clamp(-50_000, 50_000);
                let now = Instant::now();
                let away = Duration::from_micros(ahead.unsigned_abs());
                this.move_wave(if ahead < 0 { now - away } else { now + away })
            }
        ));
    }

    fn move_wave(&self, now: Instant) -> glib::ControlFlow {
        let frame = if self.power.is_power_saver_enabled() { FRAME_SAVING } else { FRAME };
        let passed = self.drawn.get().map_or(frame, |drawn| now.saturating_duration_since(drawn));
        if passed < frame {
            return glib::ControlFlow::Continue;
        }
        let meter = self.meter.borrow();
        let heard = meter.as_ref().and_then(|meter| self.head.borrow_mut().levels(meter, now));
        let mut wave = self.wave.borrow_mut();
        wave.follow(&heard.unwrap_or([0.0; POINTS]), passed);
        self.eq.show_levels(wave.height());
        if wave.at_rest() && !meter.as_ref().is_some_and(Meter::hears) {
            self.drawn.set(None);
            return glib::ControlFlow::Break;
        }
        self.drawn.set(Some(now));
        glib::ControlFlow::Continue
    }

    /// What can be said about an output other than the laptop's speaker.
    fn device_popover(self: &Rc<Self>) -> gtk::Popover {
        let device = self.device.borrow().clone();
        let content = column(10);
        content.add_css_class("device-menu");
        let popover = gtk::Popover::builder().child(&content).build();
        let wrapped = |text: &str, class: &str| {
            gtk::Label::builder()
                .label(text)
                .xalign(0.0)
                .wrap(true)
                .wrap_mode(gtk::pango::WrapMode::WordChar)
                .max_width_chars(32)
                .css_classes([class])
                .build()
        };
        content.append(&wrapped(&device.label, "scene-name"));
        if !self.set_up.get() {
            content.append(&wrapped(&gettext("Not set up yet, so it plays as it is."), "dim"));
            return popover;
        }
        let kinds = adw::ToggleGroup::builder().homogeneous(true).build();
        for (kind, name) in [(Kind::Headphones, gettext("Headphones")), (Kind::Speakers, gettext("Speakers"))] {
            kinds.add(adw::Toggle::builder().name(kind.key()).label(&name).build());
        }
        let kind = self.settings.get().kind;
        kinds.set_active_name(Some(kind.key()));
        kinds.update_property(&[gtk::accessible::Property::Label(&gettext("Kind of output"))]);
        let does = wrapped(&space_does(kind), "dim");
        content.append(&kinds);
        content.append(&does);
        kinds.connect_active_name_notify(glib::clone!(
            #[weak(rename_to = this)]
            self,
            move |group| {
                let Some(kind) = group.active_name().and_then(|name| Kind::from_key(&name)) else { return };
                does.set_label(&space_does(kind));
                this.change(Settings { kind, ..this.settings.get() });
            }
        ));
        let forget = gtk::Button::builder().label(gettext("Stop Shaping…")).css_classes(["flat"]).build();
        forget.connect_clicked(glib::clone!(
            #[weak(rename_to = this)]
            self,
            #[weak]
            popover,
            move |_| {
                popover.popdown();
                this.ask_to_forget(device.clone());
            }
        ));
        content.append(&forget);
        popover
    }

    fn ask_to_forget(self: &Rc<Self>, device: Device) {
        let dialog = adw::AlertDialog::builder()
            .heading(fill("Stop shaping {}?", &device.label))
            .body(gettext("It will play as it is, and its settings here are removed. Your presets stay. Sound pauses for a moment."))
            .default_response("cancel")
            .close_response("cancel")
            .build();
        dialog.add_responses(&[("cancel", &gettext("Cancel")), ("stop", &gettext("Stop Shaping"))]);
        dialog.set_response_appearance("stop", adw::ResponseAppearance::Destructive);
        dialog.connect_response(
            Some("stop"),
            glib::clone!(
                #[weak(rename_to = this)]
                self,
                move |_, _| {
                    if this.device.borrow().sink == device.sink {
                        this.set_up.set(false);
                        this.settings.set(Settings::start(device.kind));
                        this.changed_at.set(None);
                        this.show_settings();
                    }
                    this.worker.borrow().send(Job::Forget(device.clone()));
                }
            ),
        );
        dialog.present(Some(&self.window));
    }

    fn presets_popover(self: &Rc<Self>) -> gtk::Popover {
        let list = column(2);
        let popover = gtk::Popover::builder().child(&list).build();
        let active = preset::matching(&self.settings.get(), &self.own.borrow());
        let row = |name: &str, shown: &str, settings: Settings, removable: bool| {
            let row = gtk::Box::new(gtk::Orientation::Horizontal, 4);
            row.add_css_class("preset-row");
            let text = gtk::Label::builder()
                .label(shown)
                .xalign(0.0)
                .max_width_chars(28)
                .ellipsize(gtk::pango::EllipsizeMode::End)
                .build();
            let choose =
                gtk::Button::builder().child(&text).hexpand(true).css_classes(["flat"]).width_request(180).build();
            if active.as_deref() == Some(name) {
                row.add_css_class("chosen");
            }
            choose.connect_clicked(glib::clone!(
                #[weak(rename_to = this)]
                self,
                #[weak]
                popover,
                move |_| {
                    popover.popdown();
                    this.change(settings);
                }
            ));
            row.append(&choose);
            if removable {
                let tip = fill("Delete {}", shown);
                let delete = gtk::Button::builder()
                    .icon_name("user-trash-symbolic")
                    .tooltip_text(&tip)
                    .css_classes(["flat"])
                    .build();
                delete.update_property(&[gtk::accessible::Property::Label(&tip)]);
                let name = name.to_owned();
                delete.connect_clicked(glib::clone!(
                    #[weak(rename_to = this)]
                    self,
                    #[weak]
                    popover,
                    move |_| {
                        popover.popdown();
                        this.delete_preset(&name);
                    }
                ));
                row.append(&delete);
            }
            list.append(&row);
        };
        let flat = BuiltIn::Flat;
        let kind = self.settings.get().kind;
        row(flat.name(), &preset_name(flat), flat.settings(kind), false);
        let own = self.own.borrow();
        if preset::usable(&own, kind).next().is_none() {
            let hint = gettext("Change the sound, then choose Save as Preset to keep it here.");
            let hint = gtk::Label::builder()
                .label(hint)
                .wrap(true)
                .max_width_chars(26)
                .xalign(0.0)
                .css_classes(["dim"])
                .build();
            for set in [
                gtk::Widget::set_margin_top,
                gtk::Widget::set_margin_bottom,
                gtk::Widget::set_margin_start,
                gtk::Widget::set_margin_end,
            ] {
                set(hint.upcast_ref(), 8);
            }
            list.append(&hint);
        }
        for own in preset::usable(&own, kind) {
            row(&own.name, &own.name, Settings { kind, ..own.settings }, true);
        }
        popover
    }

    fn ask_preset_name(self: &Rc<Self>) {
        let entry = adw::EntryRow::builder().title(gettext("Name")).activates_default(true).max_length(60).build();
        let group = adw::PreferencesGroup::new();
        group.add(&entry);
        let dialog = adw::AlertDialog::builder()
            .heading(gettext("Save as Preset"))
            .extra_child(&group)
            .default_response("save")
            .close_response("cancel")
            .build();
        dialog.add_responses(&[("cancel", &gettext("Cancel")), ("save", &gettext("Save"))]);
        dialog.set_response_appearance("save", adw::ResponseAppearance::Suggested);
        dialog.set_response_enabled("save", false);
        let settings = self.settings.get();
        // Texts stay outside the clone! macros, where xgettext does not look.
        let (keep, replace) = (gettext("Save"), gettext("Replace"));
        let (built_in, taken_name) = (
            gettext("That name belongs to a built-in preset."),
            gettext("A preset with this name exists and will be replaced."),
        );
        let saved = |name: &str| fill("Saved {}", name);
        entry.connect_changed(glib::clone!(
            #[weak(rename_to = this)]
            self,
            #[weak]
            dialog,
            move |entry| {
                let mut trial = this.own.borrow().clone();
                let before = trial.len();
                let result = preset::put(&mut trial, &entry.text(), settings);
                let taken = result.is_ok() && trial.len() == before;
                dialog.set_response_enabled("save", result.is_ok());
                dialog.set_response_label("save", if taken { &replace } else { &keep });
                dialog.set_body(match result {
                    Err(BadName::BuiltIn) => &built_in,
                    Ok(()) if taken => &taken_name,
                    _ => "",
                });
            }
        ));
        dialog.connect_response(
            Some("save"),
            glib::clone!(
                #[weak(rename_to = this)]
                self,
                #[weak]
                entry,
                move |_, _| {
                    let name = entry.text().trim().to_owned();
                    if preset::put(&mut this.own.borrow_mut(), &name, settings).is_ok() {
                        this.keep_presets(&saved(&name));
                    }
                }
            ),
        );
        dialog.present(Some(&self.window));
        entry.grab_focus();
    }

    /// Writes the list of presets and says what happened.
    fn keep_presets(&self, done: &str) {
        let said = match store::save_presets(&self.own.borrow()) {
            Ok(()) => done.to_owned(),
            Err(error) => explain(&error),
        };
        self.toasts.add_toast(toast(&said));
        self.show_settings();
    }

    fn delete_preset(self: &Rc<Self>, name: &str) {
        let kind = self.settings.get().kind;
        let is_it = |p: &Preset| p.name == name && p.settings.kind.shares_presets_with(kind);
        let Some(index) = self.own.borrow().iter().position(is_it) else { return };
        let gone = self.own.borrow_mut().remove(index);
        if let Err(error) = store::save_presets(&self.own.borrow()) {
            self.toasts.add_toast(toast(&explain(&error)));
        }
        self.show_settings();
        let deleted = toast(&fill("Deleted {}", name));
        deleted.set_button_label(Some(&gettext("Undo")));
        let restored = fill("Restored {}", name);
        deleted.connect_button_clicked(glib::clone!(
            #[weak(rename_to = this)]
            self,
            move |_| {
                if preset::usable(&this.own.borrow(), gone.settings.kind).any(|p| p.name == gone.name) {
                    return; // The name has been used again since.
                }
                let at = index.min(this.own.borrow().len());
                this.own.borrow_mut().insert(at, gone.clone());
                this.keep_presets(&restored);
            }
        ));
        self.toasts.add_toast(deleted);
    }

    fn show_about(self: &Rc<Self>) {
        // Name, version, license, links and what is new come from the same file software centres read.
        let about = adw::AboutDialog::from_appdata(
            "/io/github/SaladinSetyo/Boomlet/metainfo.xml",
            Some(env!("CARGO_PKG_VERSION")),
        );
        about.set_application_icon(APP_ID);
        about.set_version(env!("CARGO_PKG_VERSION"));
        about.set_copyright("© 2026 Saladin Setyo");
        about.set_developers(&["Saladin Setyo https://github.com/SaladinSetyo"]);
        about.set_comments(
            &[
                gettext("Boomlet shapes everything the laptop's speaker plays: music gets round bass and kicks that land, films keep clear dialogue, and voices stay up front. Headphones and other speakers each get a sound of their own, and the window follows whatever is playing."),
                gettext("PipeWire does the work, with filters it already has. Boomlet sets them up and changes them while the sound plays. The effect keeps working when this window is closed, and is on again at every login."),
                gettext("The wave shows how loud each frequency is in what plays, and the line above it is your equalizer. It never uses the microphone, and nothing is recorded or sent anywhere."),
                gettext("The laptop part is made for one machine, the MSI Prestige 16 AI+, and tuned by measuring its speaker and by ear."),
            ]
            .join("\n\n"),
        );
        about.add_link(&gettext("Documentation"), concat!(env!("CARGO_PKG_REPOSITORY"), "#documentation"));
        about.add_link(
            &gettext("What the speaker can do"),
            concat!(env!("CARGO_PKG_REPOSITORY"), "/blob/main/docs/speaker.md"),
        );
        about.present(Some(&self.window));
    }
}
