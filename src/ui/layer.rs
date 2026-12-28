//! A layer of the graph. A layer that rarely changes is painted once and kept as a picture; otherwise GTK would paint it
//! again for every frame of the wave that moves behind it. A layer that moves gives the graphics card simple shapes
//! instead: painting it on the processor took four times as long.

use adw::prelude::*;
use adw::subclass::prelude::*;
use gtk::{cairo, gdk, glib, graphene};
use std::cell::{OnceCell, RefCell};

type Paint = Box<dyn Fn(&cairo::Context, f64, f64, gdk::RGBA)>;
type Shape = Box<dyn Fn(&gtk::Snapshot, f64, f64, gdk::RGBA)>;

pub enum Content {
    Kept(Paint),
    Moving(Shape),
}

/// The size, scale and colour a kept picture was painted for.
type Look = (i32, i32, i32, gdk::RGBA);

mod imp {
    use super::*;

    #[derive(Default)]
    pub struct Layer {
        pub content: OnceCell<Content>,
        pub kept: RefCell<Option<(Look, gdk::MemoryTexture)>>,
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
            let obj = self.obj();
            let (width, height, color) = (obj.width(), obj.height(), obj.color());
            if width <= 0 || height <= 0 {
                return;
            }
            let paint = match self.content.get() {
                Some(Content::Kept(paint)) => paint,
                Some(Content::Moving(shape)) => return shape(snapshot, width.into(), height.into(), color),
                None => return,
            };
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
    /// A layer that is painted once, and again only after `repaint` or when its size or colour changes.
    pub fn kept(class: &str, paint: impl Fn(&cairo::Context, f64, f64, gdk::RGBA) + 'static) -> Self {
        Self::with(class, Content::Kept(Box::new(paint)))
    }

    /// A layer that changes all the time.
    pub fn moving(class: &str, shape: impl Fn(&gtk::Snapshot, f64, f64, gdk::RGBA) + 'static) -> Self {
        Self::with(class, Content::Moving(Box::new(shape)))
    }

    fn with(class: &str, content: Content) -> Self {
        let layer: Self = glib::Object::builder().property("can-target", false).build();
        layer.add_css_class(class);
        let _ = layer.imp().content.set(content);
        layer
    }

    pub fn repaint(&self) {
        self.imp().kept.replace(None);
        self.queue_draw();
    }
}
