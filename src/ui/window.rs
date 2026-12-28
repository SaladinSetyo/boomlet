use super::eq_view::EqView;
use super::worker::{Event, Job, Worker};
use super::APP_ID;
use crate::cli::explain;
use crate::i18n::{fill, gettext, preset_name};
use adw::prelude::*;
use boomlet::pipewire::{Output, Status};
use boomlet::preset::{self, BadName, BuiltIn, Preset};
use boomlet::settings::Settings;
use boomlet::spectrum::{Levels, Meter, PlayHead, POINTS};
use boomlet::store;
use gtk::{gio, glib};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::{Duration, Instant};

/// After this long the wave has fallen to a third when the sound stops.
const FALL: Duration = Duration::from_millis(170);
/// The wave is drawn with the screen, up to about 60 times a second. A 120 Hz screen skips every other frame.
const FRAME: Duration = Duration::from_millis(13);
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
    scenes: adw::ToggleGroup,
    presets_button: gtk::MenuButton,
    presets_name: gtk::Label,
    eq: EqView,
    levels: [(gtk::Scale, gtk::Label); 3],
    note: gtk::Label,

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
    wave: Cell<Levels>,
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

fn column(spacing: i32) -> gtk::Box {
    gtk::Box::new(gtk::Orientation::Vertical, spacing)
}

impl Window {
    pub fn new(app: &adw::Application) -> Rc<Self> {
        let (events, inbox) = async_channel::unbounded();
        let settings = store::load().unwrap_or_default();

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
        let levels = [gettext("Kick"), gettext("Treble"), gettext("Bass")].map(|name| {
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
            (scale, value)
        });
        let note = gtk::Label::builder()
            .xalign(0.0)
            .hexpand(true)
            .ellipsize(gtk::pango::EllipsizeMode::End)
            .css_classes(["dim"])
            .build();
        let reset = gtk::Button::builder()
            .label(gettext("Reset to Music"))
            .action_name("win.reset")
            .css_classes(["flat"])
            .build();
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
            scenes,
            presets_button,
            presets_name,
            eq,
            levels,
            note,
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
            wave: Cell::new([0.0; POINTS]),
            drawn: Cell::new(None),
            watch: RefCell::new(None),
        });
        this.connect(app);
        this.listen(inbox);
        this.follow_file();
        this.follow_sound();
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
                    *[&mut next.kick, &mut next.treble, &mut next.bass][i] = value;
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
                    this.change(scene.settings());
                }
            }
        ));
        self.switch.connect_active_notify(glib::clone!(
            #[weak(rename_to = this)]
            self,
            move |switch| {
                if !this.showing.get() {
                    this.switching.set(this.switching.get() + 1);
                    this.worker.borrow().send(Job::Enable(switch.is_active()));
                }
            }
        ));
        self.banner.connect_button_clicked(glib::clone!(
            #[weak(rename_to = this)]
            self,
            move |banner| {
                banner.set_sensitive(false);
                this.worker.borrow().send(Job::Start);
            }
        ));
        self.presets_button.set_create_popup_func(glib::clone!(
            #[weak(rename_to = this)]
            self,
            move |button| button.set_popover(Some(&this.presets_popover()))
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
        action("reset", &["<Control>r"], |this| this.change(Settings::default()));
        action("save-preset", &["<Control>s"], Self::ask_preset_name);
        action("about", &[], Self::show_about);
        action("quit", &["<Control>q", "<Control>w"], |this| this.window.close());
    }

    /// A change by hand: shown, heard and saved.
    fn change(&self, next: Settings) {
        // Keys reach this even while the controls are greyed out.
        if self.status.borrow().as_ref().is_some_and(|s| !s.has_speaker) {
            return;
        }
        self.settings.set(next);
        self.changed_at.set(Some(Instant::now()));
        self.show_settings();
        self.worker.borrow().send(Job::Apply(next));
    }

    fn show_settings(&self) {
        let settings = self.settings.get();
        self.showing.set(true);
        self.eq.show_gains(settings.heard_gains());
        for ((scale, value), level) in self.levels.iter().zip([settings.kick, settings.treble, settings.bass]) {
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
        let text = match status.as_ref() {
            Some(s) if s.node.is_none() || !s.has_speaker => String::new(),
            Some(s) if !s.enabled => gettext("Off: this is the original sound"),
            Some(Status { output: Output::Other(_), .. }) => gettext("Changes apply when the laptop speaker is back"),
            _ if own_sound => gettext("Your own sound, not saved as a preset yet"),
            _ => gettext("Shaping the laptop speaker"),
        };
        self.note.set_label(&text);
    }

    fn show_status(&self, status: Status) {
        let (title, button) = match &status {
            s if !s.has_speaker => {
                (gettext("This computer does not have the speaker Boomlet is made for, so nothing is changed."), None)
            }
            s if s.node.is_none() => (gettext("The effect is not running."), Some(gettext("Start Effect"))),
            Status { output: Output::Other(name), .. } => {
                (fill("Sound goes to {}. Boomlet only shapes the laptop speaker, so it is paused.", name), None)
            }
            _ => (String::new(), None),
        };
        self.banner.set_sensitive(true);
        self.banner.set_title(&title);
        self.banner.set_button_label(button.as_deref());
        self.banner.set_revealed(!title.is_empty());
        self.content.set_sensitive(status.has_speaker);
        self.switch.set_sensitive(status.node.is_some());
        for panel in &self.panels {
            if status.node.is_some() && status.enabled && !matches!(status.output, Output::Other(_)) {
                panel.remove_css_class("waiting");
            } else {
                panel.add_css_class("waiting");
            }
        }
        // Setting a switch stops it in the middle of its slide and loses the click, even when nothing changes. So it is
        // left alone unless it is wrong, and while a click is still on its way to PipeWire.
        if self.switching.get() == 0 && self.switch.is_active() != status.enabled {
            self.showing.set(true);
            self.switch.set_active(status.enabled);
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
        let file = gio::File::for_path(store::effect_file());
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
        if let Some(settings) = store::load().filter(|s| *s != self.settings.get()) {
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

        self.meter.replace(Some(Meter::start()));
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
        let passed = self.drawn.get().map_or(FRAME, |drawn| now.saturating_duration_since(drawn));
        if passed < FRAME {
            return glib::ControlFlow::Continue;
        }
        let heard = self.meter.borrow().as_ref().and_then(|meter| self.head.borrow_mut().levels(meter, now));
        let left = (-passed.as_secs_f32() / FALL.as_secs_f32()).exp();
        let before = self.wave.get();
        let next: Levels = std::array::from_fn(|i| {
            let level = heard.map_or(0.0, |heard| heard[i]).max(before[i] * left);
            if level < 0.004 {
                0.0
            } else {
                level
            }
        });
        if next != before {
            self.wave.set(next);
            self.eq.show_levels(&next);
        }
        let quiet = heard.is_none() || !self.meter.borrow().as_ref().is_some_and(Meter::hears);
        if quiet && next == [0.0; POINTS] {
            self.drawn.set(None);
            return glib::ControlFlow::Break;
        }
        self.drawn.set(Some(now));
        glib::ControlFlow::Continue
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
        row(flat.name(), &preset_name(flat), flat.settings(), false);
        let own = self.own.borrow();
        if own.is_empty() {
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
        for own in own.iter() {
            row(&own.name, &own.name, own.settings, true);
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
        let Some(index) = self.own.borrow().iter().position(|p| p.name == name) else { return };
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
                if this.own.borrow().iter().any(|p| p.name == gone.name) {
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
                gettext("Boomlet shapes everything the laptop's speaker plays: music gets round bass and kicks that land, films keep clear dialogue, and voices stay up front. Headphones and other outputs are left alone."),
                gettext("PipeWire does the work, with filters it already has. Boomlet sets them up and changes them while the sound plays. The effect keeps working when this window is closed, and is on again at every login."),
                gettext("The wave shows how loud each frequency is in what goes to the speaker, and the line above it is your equalizer. It never uses the microphone, and nothing is recorded or sent anywhere."),
                gettext("Boomlet is made for one laptop, the MSI Prestige 16 AI+, and tuned by measuring its speaker and by ear."),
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
