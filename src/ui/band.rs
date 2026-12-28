//! One band of the equalizer: a vertical slider whose handle sits on the graph.

use adw::prelude::*;
use adw::subclass::prelude::*;
use boomlet::settings::{tidy_gain, GAIN_LIMIT};
use gtk::{gdk, glib};
use std::cell::{Cell, OnceCell, RefCell};

/// Space above and below the ±12 dB range, so the handle fits at both ends.
pub const PAD: i32 = 16;
pub const WIDTH: i32 = 46;
const RING: i32 = 22;
const LINE: i32 = 4;

type Changed = Box<dyn Fn(f64)>;

mod imp {
    use super::*;

    #[derive(Default)]
    pub struct Band {
        pub gain: Cell<f64>,
        /// How far below the middle of the handle it was grabbed.
        pub grip: Cell<f64>,
        pub parts: OnceCell<[gtk::Box; 3]>,
        pub changed: RefCell<Option<Changed>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Band {
        const NAME: &'static str = "BoomletBand";
        type Type = super::Band;
        type ParentType = gtk::Widget;
        type Interfaces = (gtk::AccessibleRange,);

        fn class_init(class: &mut Self::Class) {
            class.set_css_name("band");
            class.set_accessible_role(gtk::AccessibleRole::Slider);
        }
    }

    impl ObjectImpl for Band {
        fn constructed(&self) {
            self.parent_constructed();
            let obj = self.obj();
            let parts = ["track", "stem", "ring"].map(|class| {
                let part = gtk::Box::builder().css_classes([class]).can_target(false).build();
                part.set_parent(&*obj);
                part
            });
            let _ = self.parts.set(parts);
            obj.set_focusable(true);
            obj.set_cursor_from_name(Some("ns-resize"));
            obj.update_property(&[
                gtk::accessible::Property::ValueMin(-GAIN_LIMIT),
                gtk::accessible::Property::ValueMax(GAIN_LIMIT),
                gtk::accessible::Property::Orientation(gtk::Orientation::Vertical),
            ]);
            obj.follow_pointer();
            obj.follow_keys();
        }

        fn dispose(&self) {
            for part in self.parts.get().into_iter().flatten() {
                part.unparent();
            }
        }
    }

    impl WidgetImpl for Band {
        fn measure(&self, orientation: gtk::Orientation, _for_size: i32) -> (i32, i32, i32, i32) {
            let size = if orientation == gtk::Orientation::Horizontal { WIDTH } else { 120 };
            (size, size, -1, -1)
        }

        fn size_allocate(&self, width: i32, _height: i32, _baseline: i32) {
            let obj = self.obj();
            let Some([track, stem, ring]) = self.parts.get() else { return };
            let (zero, at) = (obj.y_of(0.0).round() as i32, obj.y_of(self.gain.get()).round() as i32);
            let place = |part: &gtk::Box, w: i32, from: i32, to: i32| {
                part.measure(gtk::Orientation::Horizontal, -1);
                part.size_allocate(&gtk::Allocation::new((width - w) / 2, from, w, (to - from).max(0)), -1);
            };
            place(track, LINE, obj.y_of(GAIN_LIMIT) as i32, obj.y_of(-GAIN_LIMIT) as i32);
            place(stem, LINE, zero.min(at), zero.max(at));
            place(ring, RING, at - RING / 2, at + RING / 2);
        }
    }

    impl AccessibleImpl for Band {}

    impl AccessibleRangeImpl for Band {
        fn set_current_value(&self, value: f64) -> bool {
            self.obj().choose(value);
            true
        }
    }
}

glib::wrapper! {
    pub struct Band(ObjectSubclass<imp::Band>)
        @extends gtk::Widget,
        @implements gtk::Accessible, gtk::AccessibleRange, gtk::Buildable, gtk::ConstraintTarget;
}

impl Default for Band {
    fn default() -> Self {
        glib::Object::new()
    }
}

impl Band {
    pub fn connect_changed(&self, call: impl Fn(f64) + 'static) {
        self.imp().changed.replace(Some(Box::new(call)));
    }

    /// Shows a gain without reporting it as a change.
    pub fn show_gain(&self, gain: f64) {
        self.imp().gain.set(gain);
        self.update_property(&[
            gtk::accessible::Property::ValueNow(gain),
            gtk::accessible::Property::ValueText(&format!("{gain:+.1} dB")),
        ]);
        self.queue_allocate();
    }

    /// A gain chosen by hand: shown, and reported when it is a new one.
    fn choose(&self, gain: f64) {
        let gain = tidy_gain((gain * 10.0).round() / 10.0);
        if gain == self.imp().gain.get() {
            return;
        }
        self.show_gain(gain);
        if let Some(call) = self.imp().changed.borrow().as_ref() {
            call(gain);
        }
    }

    fn y_of(&self, gain: f64) -> f64 {
        let span = f64::from((self.height() - 2 * PAD).max(1));
        f64::from(PAD) + span * (GAIN_LIMIT - gain) / (2.0 * GAIN_LIMIT)
    }

    fn gain_at(&self, y: f64) -> f64 {
        let span = f64::from((self.height() - 2 * PAD).max(1));
        let gain = GAIN_LIMIT - (y - f64::from(PAD)) * 2.0 * GAIN_LIMIT / span;
        // 0 dB is worth finding by hand.
        if gain.abs() < 0.3 {
            0.0
        } else {
            gain
        }
    }

    fn follow_pointer(&self) {
        let drag = gtk::GestureDrag::new();
        drag.connect_drag_begin(glib::clone!(
            #[weak(rename_to = band)]
            self,
            move |_, _, y| {
                band.grab_focus();
                band.add_css_class("moving");
                let off = y - band.y_of(band.imp().gain.get());
                // Taking the handle keeps it under the pointer; pressing the track elsewhere brings it there.
                let grabbed = off.abs() <= f64::from(RING);
                band.imp().grip.set(if grabbed { off } else { 0.0 });
                if !grabbed {
                    band.choose(band.gain_at(y));
                }
            }
        ));
        drag.connect_drag_update(glib::clone!(
            #[weak(rename_to = band)]
            self,
            move |drag, _, dy| {
                if let Some((_, y)) = drag.start_point() {
                    if dy != 0.0 {
                        band.choose(band.gain_at(y + dy - band.imp().grip.get()));
                    }
                }
            }
        ));
        drag.connect_drag_end(glib::clone!(
            #[weak(rename_to = band)]
            self,
            move |_, _, _| band.remove_css_class("moving")
        ));
        self.add_controller(drag);
    }

    fn follow_keys(&self) {
        let keys = gtk::EventControllerKey::new();
        keys.connect_key_pressed(glib::clone!(
            #[weak(rename_to = band)]
            self,
            #[upgrade_or]
            glib::Propagation::Proceed,
            move |_, key, _, _| {
                let now = band.imp().gain.get();
                let next = match key {
                    gdk::Key::Up | gdk::Key::KP_Up => now + 0.5,
                    gdk::Key::Down | gdk::Key::KP_Down => now - 0.5,
                    gdk::Key::Page_Up | gdk::Key::KP_Page_Up => now + 3.0,
                    gdk::Key::Page_Down | gdk::Key::KP_Page_Down => now - 3.0,
                    gdk::Key::Home | gdk::Key::KP_Home => GAIN_LIMIT,
                    gdk::Key::End | gdk::Key::KP_End => -GAIN_LIMIT,
                    _ => return glib::Propagation::Proceed,
                };
                band.choose(next);
                glib::Propagation::Stop
            }
        ));
        self.add_controller(keys);
    }
}
