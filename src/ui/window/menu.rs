//! The menu under the name of the output: its volume, the other outputs, the codec for Bluetooth, and what kind of output
//! it is. It has what is needed while listening; the rest stays in the system settings.

use super::*;
use boomlet::pipewire::{Codec, Volume};

/// How long the volume in the menu is left alone after it was changed here. PipeWire needs a moment to know about it.
const VOLUME_RESTS: Duration = Duration::from_millis(900);

pub struct Menu {
    popover: gtk::Popover,
    shows: Shows,
    volume: gtk::Scale,
    percent: gtk::Label,
    mute: gtk::Button,
    codecs: gtk::Box,
}

/// What the menu lists. While this stays the same, only the volume in it moves.
#[derive(PartialEq)]
struct Shows {
    sink: String,
    outputs: Vec<Device>,
    codecs: Vec<Codec>,
    set_up: bool,
}

fn volume_icon(volume: Volume) -> &'static str {
    match volume.percent {
        _ if volume.muted => "audio-volume-muted-symbolic",
        0 => "audio-volume-muted-symbolic",
        1..=33 => "audio-volume-low-symbolic",
        34..=66 => "audio-volume-medium-symbolic",
        _ => "audio-volume-high-symbolic",
    }
}

pub fn kind_icon(kind: Kind) -> &'static str {
    match kind {
        Kind::Laptop => "computer-symbolic",
        Kind::Headphones => "audio-headphones-symbolic",
        Kind::Speakers => "audio-speakers-symbolic",
    }
}

fn text(text: &str, class: &str) -> gtk::Label {
    gtk::Label::builder()
        .label(text)
        .xalign(0.0)
        .wrap(true)
        .wrap_mode(gtk::pango::WrapMode::WordChar)
        .max_width_chars(34)
        .css_classes([class])
        .build()
}

/// One of several things to choose from. Not a radio button: those choose as soon as an arrow key passes over them, and
/// every choice here interrupts the sound.
fn choice(name: &str, icon: Option<&str>, chosen: bool) -> gtk::Button {
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 10);
    if let Some(icon) = icon {
        row.append(&gtk::Image::from_icon_name(icon));
    }
    row.append(
        &gtk::Label::builder()
            .label(name)
            .xalign(0.0)
            .hexpand(true)
            .max_width_chars(28)
            .ellipsize(gtk::pango::EllipsizeMode::End)
            .build(),
    );
    let mark = gtk::Image::from_icon_name("object-select-symbolic");
    mark.set_opacity(if chosen { 1.0 } else { 0.0 });
    row.append(&mark);
    let classes = if chosen { vec!["flat", "choice", "chosen"] } else { vec!["flat", "choice"] };
    let button =
        gtk::Button::builder().child(&row).css_classes(classes).accessible_role(gtk::AccessibleRole::Radio).build();
    button.update_property(&[gtk::accessible::Property::Label(name)]);
    let checked = if chosen { gtk::AccessibleTristate::True } else { gtk::AccessibleTristate::False };
    button.update_state(&[gtk::accessible::State::Checked(checked)]);
    button
}

impl Window {
    pub(super) fn sound_menu(self: &Rc<Self>) -> gtk::Popover {
        let popover = gtk::Popover::new();
        popover.connect_closed(glib::clone!(
            #[weak(rename_to = this)]
            self,
            move |_| {
                this.menu.replace(None);
                this.worker.borrow().send(Job::Hurry(false));
            }
        ));
        self.fill_menu(&popover);
        self.worker.borrow().send(Job::Hurry(true));
        popover
    }

    fn menu_shows(&self) -> Shows {
        let status = self.status.borrow();
        Shows {
            sink: self.device.borrow().sink.clone(),
            outputs: status.as_ref().map(|s| s.outputs.clone()).unwrap_or_default(),
            codecs: status.as_ref().map(|s| s.codecs.clone()).unwrap_or_default(),
            set_up: self.set_up.get(),
        }
    }

    /// Brings the open menu up to date.
    pub(super) fn follow_menu(self: &Rc<Self>) {
        let popover = self.menu.borrow().as_ref().map(|menu| menu.popover.clone());
        let Some(popover) = popover else { return };
        if self.menu.borrow().as_ref().is_some_and(|menu| menu.shows != self.menu_shows()) {
            self.fill_menu(&popover);
        }
        if let Some(menu) = self.menu.borrow().as_ref() {
            menu.codecs.set_sensitive(true);
        }
        if self.volume_at.get().is_none_or(|at| at.elapsed() > VOLUME_RESTS) {
            self.show_volume(self.status.borrow().as_ref().map(|s| s.volume).unwrap_or_default());
        }
    }

    fn show_volume(&self, volume: Volume) {
        let menu = self.menu.borrow();
        let Some(menu) = menu.as_ref() else { return };
        self.showing.set(true);
        menu.volume.set_value(volume.percent.into());
        self.showing.set(false);
        menu.percent.set_label(&format!("{}%", volume.percent));
        menu.mute.set_icon_name(volume_icon(volume));
        let tip = if volume.muted { gettext("Unmute") } else { gettext("Mute") };
        menu.mute.set_tooltip_text(Some(&tip));
        menu.mute.update_property(&[gtk::accessible::Property::Label(&tip)]);
        if volume.muted {
            menu.volume.add_css_class("muted");
        } else {
            menu.volume.remove_css_class("muted");
        }
    }

    /// What the menu says the volume is; newer than PipeWire's word while a hand is on it.
    fn change_volume(&self, next: impl FnOnce(Volume) -> Volume) -> Volume {
        let mut status = self.status.borrow_mut();
        let volume = status.as_mut().map(|status| {
            status.volume = next(status.volume);
            status.volume
        });
        self.volume_at.set(Some(Instant::now()));
        volume.unwrap_or_default()
    }

    fn fill_menu(self: &Rc<Self>, popover: &gtk::Popover) {
        let content = column(10);
        content.add_css_class("device-menu");
        let shows = self.menu_shows();
        let device = self.device.borrow().clone();

        let mute = gtk::Button::builder().valign(gtk::Align::Center).css_classes(["flat", "circular"]).build();
        let volume = gtk::Scale::with_range(gtk::Orientation::Horizontal, 0.0, 100.0, 1.0);
        volume.set_hexpand(true);
        volume.set_draw_value(false);
        volume.set_width_request(190);
        volume.update_property(&[gtk::accessible::Property::Label(&gettext("Volume"))]);
        let percent = gtk::Label::builder().width_chars(4).xalign(1.0).css_classes(["level-value"]).build();
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 4);
        row.append(&mute);
        row.append(&volume);
        row.append(&percent);
        content.append(&row);
        volume.connect_value_changed(glib::clone!(
            #[weak(rename_to = this)]
            self,
            move |scale| {
                if this.showing.get() {
                    return;
                }
                let percent = scale.value().round() as u32;
                let volume = this.change_volume(|_| Volume { percent, muted: false });
                this.show_volume(volume);
                this.worker.borrow().send(Job::Volume(this.device.borrow().clone(), percent));
            }
        ));
        mute.connect_clicked(glib::clone!(
            #[weak(rename_to = this)]
            self,
            move |_| {
                let volume = this.change_volume(|now| Volume { muted: !now.muted, ..now });
                this.show_volume(volume);
                this.worker.borrow().send(Job::Mute(this.device.borrow().clone(), volume.muted));
            }
        ));

        if shows.outputs.len() > 1 {
            content.append(&text(&gettext("Output"), "scene-name"));
            let list = column(2);
            for output in &shows.outputs {
                let kind = store::load(output).map_or(output.kind, |s| s.kind);
                let chosen = output.sink == device.sink;
                let button = choice(&device_name(output), Some(kind_icon(kind)), chosen);
                let output = output.clone();
                button.connect_clicked(glib::clone!(
                    #[weak(rename_to = this)]
                    self,
                    #[weak]
                    popover,
                    move |_| {
                        popover.popdown();
                        if !chosen {
                            this.worker.borrow().send(Job::Choose(output.clone()));
                        }
                    }
                ));
                list.append(&button);
            }
            content.append(&list);
        }

        let codecs = column(2);
        if !shows.codecs.is_empty() {
            content.append(&text(&gettext("Bluetooth codec"), "scene-name"));
            for codec in &shows.codecs {
                let button = choice(&codec.name, None, codec.active);
                let (device, name, active) = (device.clone(), codec.name.clone(), codec.active);
                button.connect_clicked(glib::clone!(
                    #[weak(rename_to = this)]
                    self,
                    #[weak]
                    codecs,
                    move |_| {
                        if !active {
                            // The output goes away and comes back, which takes a second or two.
                            codecs.set_sensitive(false);
                            this.worker.borrow().send(Job::Codec(device.clone(), name.clone()));
                        }
                    }
                ));
                codecs.append(&button);
            }
            content.append(&codecs);
            if !shows.codecs.iter().any(|codec| codec.active) {
                content.append(&text(&gettext("The microphone is in use, so a codec for calls plays now."), "dim"));
            }
        }

        if !device.is_laptop() {
            self.add_kind(&content, popover, &device);
        }

        let scroller = gtk::ScrolledWindow::builder()
            .child(&content)
            .hscrollbar_policy(gtk::PolicyType::Never)
            .propagate_natural_height(true)
            .propagate_natural_width(true)
            .max_content_height(560)
            .build();
        popover.set_child(Some(&scroller));
        self.menu.replace(Some(Menu { popover: popover.clone(), shows, volume, percent, mute, codecs }));
        self.show_volume(self.status.borrow().as_ref().map(|s| s.volume).unwrap_or_default());
    }

    /// What can be said about an output other than the laptop's speaker.
    fn add_kind(self: &Rc<Self>, content: &gtk::Box, popover: &gtk::Popover, device: &Device) {
        content.append(&text(&device.label, "scene-name"));
        if !self.set_up.get() {
            content.append(&text(&gettext("Not set up yet, so it plays as it is."), "dim"));
            return;
        }
        let kinds = adw::ToggleGroup::builder().homogeneous(true).build();
        for (kind, name) in [(Kind::Headphones, gettext("Headphones")), (Kind::Speakers, gettext("Speakers"))] {
            kinds.add(adw::Toggle::builder().name(kind.key()).label(&name).build());
        }
        let kind = self.settings.get().kind;
        kinds.set_active_name(Some(kind.key()));
        kinds.update_property(&[gtk::accessible::Property::Label(&gettext("Kind of output"))]);
        let does = text(&space_does(kind), "dim");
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
        let device = device.clone();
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
    }
}
