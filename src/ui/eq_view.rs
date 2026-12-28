//! The graph: the moving wave, the equalizer line that caps it, and the six handles.

use super::band::{Band, PAD, WIDTH};
use super::layer::Layer;
use crate::i18n::gettext;
use adw::prelude::*;
use adw::subclass::prelude::*;
use boomlet::response::curve_db;
use boomlet::settings::{Gains, BANDS, BAND_COUNT, GAIN_LIMIT};
use boomlet::spectrum::{point_hz, Levels, HIGH_HZ, LOW_HZ, POINTS};
use gtk::{cairo, gdk, glib};
use std::cell::{Cell, OnceCell, RefCell};
use std::rc::Rc;

const LEFT: i32 = 26;
const RIGHT: i32 = 66;
const TOP: i32 = 14;
const AXIS: [f64; 5] = [12.0, 6.0, 0.0, -6.0, -12.0];

/// Positions inside the plot, in its own coordinates.
#[derive(Clone, Copy)]
struct Plot {
    width: f64,
    height: f64,
}

impl Plot {
    fn x(self, hz: f64) -> f64 {
        self.width * (hz / LOW_HZ).ln() / (HIGH_HZ / LOW_HZ).ln()
    }

    fn y(self, db: f64) -> f64 {
        let span = self.height - 2.0 * f64::from(PAD);
        f64::from(PAD) + span * (GAIN_LIMIT - db) / (2.0 * GAIN_LIMIT)
    }

    fn curve(self, gains: &Gains) -> impl Iterator<Item = (f64, f64)> + '_ {
        (0..=240).map(move |i| {
            let hz = LOW_HZ * (HIGH_HZ / LOW_HZ).powf(f64::from(i) / 240.0);
            // Bands that add up can pass the edge of the graph; the line stays inside.
            (self.x(hz), self.y(curve_db(gains, hz)).clamp(0.0, self.height))
        })
    }
}

struct Labels {
    name: gtk::Label,
    value: gtk::Label,
    hz: gtk::Label,
}

struct Parts {
    grid: Layer,
    wave: Layer,
    curve: Layer,
    axis: Vec<gtk::Label>,
    bands: Vec<Band>,
    labels: Vec<Labels>,
}

type Changed = Box<dyn Fn(usize, f64)>;

mod imp {
    use super::*;

    #[derive(Default)]
    pub struct EqView {
        pub(super) parts: OnceCell<Parts>,
        pub(super) gains: Rc<Cell<Gains>>,
        pub(super) levels: Cell<Option<Levels>>,
        /// The line at each point of the wave, for the current gains and height; working it out is slow.
        pub(super) ceiling: RefCell<Vec<f64>>,
        pub(super) crest: Rc<RefCell<Vec<(f64, f64)>>>,
        pub(super) changed: RefCell<Option<Changed>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for EqView {
        const NAME: &'static str = "BoomletEqView";
        type Type = super::EqView;
        type ParentType = gtk::Widget;

        fn class_init(class: &mut Self::Class) {
            class.set_css_name("eq-view");
            class.set_accessible_role(gtk::AccessibleRole::Group);
        }
    }

    impl ObjectImpl for EqView {
        fn constructed(&self) {
            self.parent_constructed();
            self.obj().build();
        }

        fn dispose(&self) {
            while let Some(child) = self.obj().first_child() {
                child.unparent();
            }
        }
    }

    impl WidgetImpl for EqView {
        fn measure(&self, orientation: gtk::Orientation, _for_size: i32) -> (i32, i32, i32, i32) {
            // Children are measured here so GTK knows their sizes before they are placed.
            let mut child = self.obj().first_child();
            while let Some(widget) = child {
                widget.measure(orientation, -1);
                child = widget.next_sibling();
            }
            match orientation {
                gtk::Orientation::Horizontal => (460, 820, -1, -1),
                _ => (300, 410, -1, -1),
            }
        }

        fn size_allocate(&self, width: i32, height: i32, _baseline: i32) {
            let Some(parts) = self.parts.get() else { return };
            let size = |w: &gtk::Label| w.preferred_size().1;
            let row = |pick: fn(&Labels) -> &gtk::Label| {
                parts.labels.iter().map(|l| size(pick(l)).height()).max().unwrap_or(0)
            };
            let rows = [row(|l| &l.name), row(|l| &l.value), row(|l| &l.hz)];
            let under: i32 = rows.iter().sum::<i32>() + 16;
            let (w, h) = ((width - LEFT - RIGHT).max(10), (height - TOP - under).max(40));
            let plot = Plot { width: f64::from(w), height: f64::from(h) };
            for area in [&parts.grid, &parts.wave, &parts.curve] {
                area.size_allocate(&gtk::Allocation::new(LEFT, TOP, w, h), -1);
            }
            self.ceiling.borrow_mut().clear();
            self.obj().lift_wave();
            for (label, db) in parts.axis.iter().zip(AXIS) {
                let s = size(label);
                let y = TOP + plot.y(db).round() as i32 - s.height() / 2;
                label.size_allocate(&gtk::Allocation::new(LEFT + w + 10, y, s.width(), s.height()), -1);
            }
            for ((band, labels), info) in parts.bands.iter().zip(&parts.labels).zip(BANDS) {
                let x = LEFT + plot.x(info.hz).round() as i32;
                band.size_allocate(&gtk::Allocation::new(x - WIDTH / 2, TOP, WIDTH, h), -1);
                let mut y = TOP + h + 4;
                for (label, tall) in [&labels.name, &labels.value, &labels.hz].into_iter().zip(rows) {
                    let s = size(label);
                    label.size_allocate(&gtk::Allocation::new(x - s.width() / 2, y, s.width(), s.height()), -1);
                    y += tall;
                }
            }
        }
    }
}

glib::wrapper! {
    pub struct EqView(ObjectSubclass<imp::EqView>)
        @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl Default for EqView {
    fn default() -> Self {
        glib::Object::new()
    }
}

/// `+9.7`, `0`, `−1.2`: short, with a real minus sign.
fn short_db(db: f64) -> String {
    let text = format!("{db:+.1}");
    if text == "+0.0" || text == "-0.0" {
        return "0".to_owned();
    }
    text.replace('-', "\u{2212}")
}

impl EqView {
    pub fn connect_changed(&self, call: impl Fn(usize, f64) + 'static) {
        self.imp().changed.replace(Some(Box::new(call)));
    }

    pub fn show_gains(&self, gains: Gains) {
        self.imp().gains.set(gains);
        let Some(parts) = self.imp().parts.get() else { return };
        for ((band, labels), gain) in parts.bands.iter().zip(&parts.labels).zip(gains) {
            band.show_gain(gain);
            labels.value.set_label(&short_db(gain));
        }
        self.move_line();
    }

    pub fn show_levels(&self, levels: &Levels) {
        self.imp().levels.set(Some(*levels));
        self.lift_wave();
    }

    /// The gains changed: the line is painted again, and the wave under it follows.
    fn move_line(&self) {
        if let Some(parts) = self.imp().parts.get() {
            parts.curve.repaint();
        }
        self.imp().ceiling.borrow_mut().clear();
        self.lift_wave();
    }

    /// Each point of the wave rises from the bottom towards the line above it, and reaches it only at full level.
    fn lift_wave(&self) {
        let imp = self.imp();
        let (Some(parts), Some(levels)) = (imp.parts.get(), imp.levels.get()) else { return };
        let plot = Plot { width: parts.wave.width().into(), height: parts.wave.height().into() };
        let floor = plot.y(-GAIN_LIMIT);
        let mut ceiling = imp.ceiling.borrow_mut();
        if ceiling.len() != POINTS {
            let gains = imp.gains.get();
            *ceiling = (0..POINTS).map(|i| plot.y(curve_db(&gains, point_hz(i))).clamp(0.0, floor)).collect();
        }
        let mut crest = imp.crest.borrow_mut();
        crest.clear();
        if levels.iter().any(|l| *l > 0.0) {
            let points = ceiling.iter().zip(levels).enumerate();
            crest.extend(
                points.map(|(i, (line, level))| (plot.x(point_hz(i)), floor - (floor - line) * f64::from(level))),
            );
        }
        let top = crest.iter().fold(floor, |top, (_, y)| top.min(*y));
        parts.wave.repaint_from(top as i32 - 2);
    }

    fn build(&self) {
        let label = |text: &str, class: &str| {
            let label = gtk::Label::builder().label(text).css_classes([class]).can_target(false).build();
            label.set_parent(self);
            label
        };
        let grid = Layer::new("eq-grid", draw_grid);
        let crest = self.imp().crest.clone();
        let wave = Layer::new("eq-wave", move |cr, w, h, color| {
            draw_wave(cr, Plot { width: w, height: h }, color, &crest.borrow())
        });
        let gains = self.imp().gains.clone();
        let curve = Layer::new("eq-curve", move |cr, w, h, color| {
            draw_curve(cr, Plot { width: w, height: h }, color, &gains.get())
        });
        for layer in [&grid, &wave, &curve] {
            layer.set_parent(self);
        }

        let axis = AXIS.iter().map(|db| label(&format!("{} dB", short_db(*db).replace(".0", "")), "eq-axis")).collect();
        let names =
            [gettext("Deep"), gettext("Body"), gettext("Warmth"), gettext("Voice"), gettext("Clarity"), gettext("Air")];
        let hertz = ["60 Hz", "150 Hz", "400 Hz", "1 kHz", "2.4 kHz", "15 kHz"];
        let labels: Vec<Labels> = names
            .iter()
            .zip(hertz)
            .map(|(name, hz)| Labels {
                name: label(name, "band-name"),
                value: label("0", "band-value"),
                hz: label(hz, "band-hz"),
            })
            .collect();
        let bands = (0..BAND_COUNT)
            .map(|i| {
                let band = Band::default();
                band.set_parent(self);
                band.update_property(&[gtk::accessible::Property::Label(&format!("{}, {}", names[i], hertz[i]))]);
                band.connect_changed(glib::clone!(
                    #[weak(rename_to = view)]
                    self,
                    move |gain| view.band_moved(i, gain)
                ));
                band
            })
            .collect();
        let _ = self.imp().parts.set(Parts { grid, wave, curve, axis, bands, labels });
    }

    fn band_moved(&self, index: usize, gain: f64) {
        let mut gains = self.imp().gains.get();
        gains[index] = gain;
        self.imp().gains.set(gains);
        if let Some(parts) = self.imp().parts.get() {
            parts.labels[index].value.set_label(&short_db(gain));
        }
        self.move_line();
        if let Some(call) = self.imp().changed.borrow().as_ref() {
            call(index, gain);
        }
    }
}

fn ink(cr: &cairo::Context, color: gdk::RGBA, alpha: f64) {
    cr.set_source_rgba(color.red().into(), color.green().into(), color.blue().into(), alpha * f64::from(color.alpha()));
}

fn draw_grid(cr: &cairo::Context, width: f64, height: f64, color: gdk::RGBA) {
    let plot = Plot { width, height };
    cr.set_line_width(1.0);
    for db in AXIS {
        let y = plot.y(db).round() + 0.5;
        ink(cr, color, if db == 0.0 { 0.45 } else { 0.16 });
        cr.move_to(0.0, y);
        cr.line_to(plot.width, y);
        let _ = cr.stroke();
    }
}

fn draw_curve(cr: &cairo::Context, plot: Plot, color: gdk::RGBA, gains: &Gains) {
    for (x, y) in plot.curve(gains) {
        cr.line_to(x, y);
    }
    ink(cr, color, 1.0);
    cr.set_line_width(2.2);
    cr.set_line_join(cairo::LineJoin::Round);
    let _ = cr.stroke();
}

/// Draws through the middle of each pair of points, bending at the points, so the wave has no corners.
fn follow(cr: &cairo::Context, points: &[(f64, f64)]) {
    let Some((&first, &last)) = points.first().zip(points.last()) else { return };
    cr.line_to(first.0, first.1);
    let mut at = first;
    for pair in points.windows(2) {
        let (bend, middle) = (pair[0], ((pair[0].0 + pair[1].0) / 2.0, (pair[0].1 + pair[1].1) / 2.0));
        let near = |end: (f64, f64)| (end.0 + (bend.0 - end.0) * 2.0 / 3.0, end.1 + (bend.1 - end.1) * 2.0 / 3.0);
        let (a, b) = (near(at), near(middle));
        cr.curve_to(a.0, a.1, b.0, b.1, middle.0, middle.1);
        at = middle;
    }
    cr.line_to(last.0, last.1);
}

fn draw_wave(cr: &cairo::Context, plot: Plot, color: gdk::RGBA, crest: &[(f64, f64)]) {
    if crest.is_empty() {
        return;
    }
    let floor = plot.y(-GAIN_LIMIT);
    let (r, g, b) = (color.red().into(), color.green().into(), color.blue().into());
    let fade = cairo::LinearGradient::new(0.0, plot.y(10.0), 0.0, floor);
    fade.add_color_stop_rgba(0.0, r, g, b, 0.50);
    fade.add_color_stop_rgba(1.0, r, g, b, 0.10);
    cr.move_to(0.0, floor);
    follow(cr, crest);
    cr.line_to(plot.width, floor);
    cr.close_path();
    let _ = cr.set_source(&fade);
    let _ = cr.fill();
    follow(cr, crest);
    ink(cr, color, 0.55);
    cr.set_line_width(1.2);
    let _ = cr.stroke();
}
