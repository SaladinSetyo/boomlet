//! The graph: the moving wave, the equalizer line that caps it, and the six handles.

use super::band::{Band, PAD, WIDTH};
use super::layer::Layer;
use crate::i18n::gettext;
use adw::prelude::*;
use adw::subclass::prelude::*;
use boomlet::response::curve_db;
use boomlet::settings::{Gains, BANDS, BAND_COUNT, GAIN_LIMIT};
use boomlet::spectrum::{point_hz, Levels, HIGH_HZ, LOW_HZ, POINTS};
use gtk::{cairo, gdk, glib, graphene};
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

    /// The height of the equalizer line at `hz`. Bands that add up can pass the edge of the graph; the line stays inside.
    /// (Not `clamp`, which panics when the graph has no size yet and its bottom is above its top.)
    fn line(self, gains: &Gains, hz: f64) -> f64 {
        self.y(curve_db(gains, hz)).max(0.0).min(self.y(-GAIN_LIMIT).max(0.0))
    }

    fn curve(self, gains: &Gains) -> impl Iterator<Item = (f64, f64)> + '_ {
        (0..=240).map(move |i| {
            let hz = LOW_HZ * (HIGH_HZ / LOW_HZ).powf(f64::from(i) / 240.0);
            (self.x(hz), self.line(gains, hz))
        })
    }
}

struct Labels {
    name: gtk::Label,
    value: gtk::Label,
    hz: gtk::Label,
}

struct Parts {
    fade: gtk::Box,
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
        pub(super) crest: Rc<RefCell<Vec<f64>>>,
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
            let (from, to) = (plot.y(10.0) as i32, plot.y(-GAIN_LIMIT) as i32 + 1);
            parts.fade.size_allocate(&gtk::Allocation::new(LEFT, TOP + from, w, (to - from).max(0)), -1);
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
        // Sound can arrive before the window has been laid out for the first time.
        if plot.width < 1.0 || plot.height < 1.0 {
            return;
        }
        let floor = plot.y(-GAIN_LIMIT);
        let mut ceiling = imp.ceiling.borrow_mut();
        if ceiling.len() != POINTS {
            let gains = imp.gains.get();
            *ceiling = (0..POINTS).map(|i| plot.line(&gains, point_hz(i))).collect();
        }
        let mut crest = imp.crest.borrow_mut();
        crest.clear();
        if levels.iter().any(|l| *l > 0.0) {
            crest.extend(ceiling.iter().zip(levels).map(|(line, level)| floor - (floor - line) * f64::from(level)));
        }
        parts.wave.repaint();
    }

    fn build(&self) {
        let label = |text: &str, class: &str| {
            let label = gtk::Label::builder().label(text).css_classes([class]).can_target(false).build();
            label.set_parent(self);
            label
        };
        let grid = Layer::kept("eq-grid", draw_grid);
        let crest = self.imp().crest.clone();
        let wave = Layer::moving("eq-wave", move |snapshot, width, height, color| {
            let ink = gdk::RGBA::new(color.red(), color.green(), color.blue(), color.alpha() * 0.5);
            let floor = Plot { width, height }.y(-GAIN_LIMIT);
            for (x, wide, y) in columns(&crest.borrow(), width) {
                let area = graphene::Rect::new(x as f32, y as f32, wide as f32, (floor - y).max(0.0) as f32);
                snapshot.append_color(&ink, &area);
            }
        });
        let gains = self.imp().gains.clone();
        let curve = Layer::kept("eq-curve", move |cr, width, height, color| {
            draw_curve(cr, Plot { width, height }, color, &gains.get());
        });
        let fade = gtk::Box::builder().css_classes(["eq-fade"]).can_target(false).build();
        // From back to front.
        wave.set_parent(self);
        fade.set_parent(self);
        grid.set_parent(self);
        curve.set_parent(self);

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
        let _ = self.imp().parts.set(Parts { fade, grid, wave, curve, axis, bands, labels });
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

/// The height of the wave's edge at `at`, counted in points: a smooth curve that bends at the points and has no corners.
fn edge(points: &[f64], at: f64) -> f64 {
    let last = points.len() - 1;
    let i = (at.round() as usize).min(last);
    let t = at - i as f64 + 0.5;
    let (before, after) = (points[i.saturating_sub(1)], points[(i + 1).min(last)]);
    0.5 * (1.0 - t) * (1.0 - t) * before + (0.5 + t * (1.0 - t)) * points[i] + 0.5 * t * t * after
}

/// The wave as plain columns: where each starts, how wide it is, and the height of its top. The graphics card draws them
/// with soft ends. A column is one pixel wide on a slope, so the edge has no steps to see, and up to three where the wave
/// is nearly level: GTK's work grows with their number. The wave fades towards the bottom because the `eq-fade` layer
/// lies over it; a gradient in every column would cost four times as much.
fn columns(crest: &[f64], width: f64) -> impl Iterator<Item = (f64, f64, f64)> + '_ {
    let step = (POINTS - 1) as f64 / width.max(1.0);
    let height = move |x: f64| edge(crest, x.min(width) * step);
    let mut x = 0.0;
    std::iter::from_fn(move || {
        if crest.len() != POINTS || x >= width {
            return None;
        }
        // Over a wide column the edge may climb a little over half a pixel.
        let climb = (height(x + 1.0) - height(x)).abs();
        let wide = (0.6 / climb.max(0.01)).clamp(1.0, 3.0).floor().min(width - x);
        let column = (x, wide, height(x + wide / 2.0));
        x += wide;
        Some(column)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use boomlet::settings::MUSIC_GAINS;

    /// The first version that followed the screen closed at once when music was playing: the graph had no size yet.
    #[test]
    fn a_graph_of_any_size_can_be_worked_out() {
        for height in 0..400 {
            let plot = Plot { width: f64::from(height), height: f64::from(height) };
            for gains in [MUSIC_GAINS, [12.0; 6], [-12.0; 6]] {
                assert!(plot.curve(&gains).all(|(_, y)| y >= 0.0 && y <= f64::from(height)), "{height}");
            }
        }
    }

    #[test]
    fn the_edge_of_the_wave_goes_through_its_points() {
        let flat = vec![7.0; POINTS];
        assert!((0..=(POINTS - 1) * 4).all(|i| (edge(&flat, i as f64 / 4.0) - 7.0).abs() < 1e-9));
        let ramp: Vec<f64> = (0..POINTS).map(|i| i as f64).collect();
        assert!((edge(&ramp, 10.25) - 10.25).abs() < 1e-9);
    }

    #[test]
    fn columns_cover_the_graph_without_steps() {
        let hill: Vec<f64> = (0..POINTS).map(|i| 150.0 + 120.0 * (i as f64 * 0.16).sin()).collect();
        let all: Vec<_> = columns(&hill, 750.5).collect();
        let end = all.iter().fold(0.0, |x, (at, wide, _)| {
            assert!((x - at).abs() < 1e-6 && *wide > 0.0, "a gap at {at}");
            at + wide
        });
        assert!((end - 750.5).abs() < 1e-6);
        // From one column to the next the edge climbs no more than its slope over one pixel, or about one pixel.
        let steepest = hill.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0, f64::max) * 127.0 / 750.5;
        assert!(all.windows(2).all(|w| (w[1].2 - w[0].2).abs() <= steepest.max(1.0) * 1.4));
        assert!(columns(&[100.0; POINTS], 750.0).count() <= 250, "a level wave needs few columns");
        assert_eq!(columns(&[], 750.0).count(), 0);
        assert_eq!(columns(&hill, 0.0).count(), 0);
    }

    #[test]
    fn gains_are_short_and_have_a_real_minus() {
        assert_eq!([9.72, 0.0, -0.04, -1.25].map(short_db), ["+9.7", "0", "0", "\u{2212}1.2"]);
    }
}
