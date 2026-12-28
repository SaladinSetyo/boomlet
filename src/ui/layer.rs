//! A layer of the graph. Parts that rarely change are painted once and kept as a picture; otherwise GTK would paint
//! them again for every frame of the wave that moves behind them.

use adw::prelude::*;
use adw::subclass::prelude::*;
use gtk::{cairo, gdk, glib, graphene};
use std::cell::{Cell, RefCell};

type Paint = Box<dyn Fn(&cairo::Context, f64, f64, gdk::RGBA)>;

/// The size, scale and colour a kept picture was painted for.
type Look = (i32, i32, i32, gdk::RGBA);

mod imp {
    use super::*;

    #[derive(Default)]
    pub struct Layer {
        pub paint: RefCell<Option<Paint>>,
        pub kept: RefCell<Option<(Look, gdk::MemoryTexture)>>,
        /// For a moving layer, the highest line it paints on; everything above stays untouched.
        pub from: Cell<Option<i32>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Layer {
        const NAME: &'static str = "BoomletLayer";
        type Type = super::Layer;
        type ParentType = gtk::Widget;

        fn class_init(class: &mut Self::Class) {
            class.set_css_name("layer");
            class.set_accessible_role(gtk::AccessibleRole::Presentation);
        }
    }

    impl ObjectImpl for Layer {}

    impl WidgetImpl for Layer {
        fn snapshot(&self, snapshot: &gtk::Snapshot) {
            let (obj, paint) = (self.obj(), self.paint.borrow());
            let (width, height, color) = (obj.width(), obj.height(), obj.color());
            let Some(paint) = paint.as_ref().filter(|_| width > 0 && height > 0) else { return };
            if let Some(from) = self.from.get() {
                let from = from.clamp(0, height);
                if from < height {
                    let area = graphene::Rect::new(0.0, from as f32, width as f32, (height - from) as f32);
                    paint(&snapshot.append_cairo(&area), width.into(), height.into(), color);
                }
                return;
            }
            let look = (width, height, obj.scale_factor(), color);
            let fresh = self.kept.borrow().as_ref().is_some_and(|(kept, _)| *kept == look);
            if !fresh {
                self.kept.replace(picture(paint, look).map(|p| (look, p)));
            }
            if let Some((_, picture)) = self.kept.borrow().as_ref() {
                snapshot.append_texture(picture, &graphene::Rect::new(0.0, 0.0, width as f32, height as f32));
            }
        }
    }
}

fn picture(paint: &Paint, (width, height, scale, color): Look) -> Option<gdk::MemoryTexture> {
    let mut surface = cairo::ImageSurface::create(cairo::Format::ARgb32, width * scale, height * scale).ok()?;
    let cr = cairo::Context::new(&surface).ok()?;
    cr.scale(scale.into(), scale.into());
    paint(&cr, width.into(), height.into(), color);
    drop(cr);
    let stride = surface.stride() as usize;
    let bytes = glib::Bytes::from(&*surface.data().ok()?);
    let format = if cfg!(target_endian = "little") {
        gdk::MemoryFormat::B8g8r8a8Premultiplied
    } else {
        gdk::MemoryFormat::A8r8g8b8Premultiplied
    };
    Some(gdk::MemoryTexture::new(width * scale, height * scale, format, &bytes, stride))
}

glib::wrapper! {
    pub struct Layer(ObjectSubclass<imp::Layer>)
        @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl Layer {
    pub fn new(class: &str, paint: impl Fn(&cairo::Context, f64, f64, gdk::RGBA) + 'static) -> Self {
        let layer: Self = glib::Object::builder().property("can-target", false).build();
        layer.add_css_class(class);
        layer.imp().paint.replace(Some(Box::new(paint)));
        layer
    }

    /// Paints a kept layer again.
    pub fn repaint(&self) {
        self.imp().kept.replace(None);
        self.queue_draw();
    }

    /// Paints a moving layer, from this line down.
    pub fn repaint_from(&self, top: i32) {
        self.imp().from.set(Some(top));
        self.queue_draw();
    }
}
