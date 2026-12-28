//! The window.

mod band;
mod eq_view;
mod layer;
mod window;
mod worker;

use adw::prelude::*;
use gtk::{gio, glib};
use std::cell::RefCell;
use std::rc::Rc;
use window::Window;

pub const APP_ID: &str = "io.github.SaladinSetyo.Boomlet";

pub fn run() -> glib::ExitCode {
    if let Err(error) = gio::resources_register_include!("boomlet.gresource") {
        eprintln!("boomlet: {error}");
        return glib::ExitCode::FAILURE;
    }
    glib::set_application_name("Boomlet");
    let app = adw::Application::builder().application_id(APP_ID).build();
    let window: Rc<RefCell<Option<Rc<Window>>>> = Rc::default();
    app.connect_activate({
        let window = window.clone();
        move |app| {
            let open = window.borrow_mut().get_or_insert_with(|| Window::new(app)).clone();
            open.present();
        }
    });
    app.connect_shutdown(move |_| {
        if let Some(window) = window.borrow_mut().take() {
            window.finish();
        }
    });
    app.run_with_args::<&str>(&[])
}
