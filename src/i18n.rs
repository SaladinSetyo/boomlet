//! Translations, through the C library's gettext.

use boomlet::device::Device;
use boomlet::preset::BuiltIn;
pub use gettextrs::gettext;
use gettextrs::{bind_textdomain_codeset, bindtextdomain, setlocale, textdomain, LocaleCategory};

const DOMAIN: &str = "boomlet";

pub fn start() {
    let folder = std::env::var("BOOMLET_LOCALEDIR").unwrap_or_else(|_| "/usr/share/locale".to_owned());
    setlocale(LocaleCategory::LcAll, "");
    // Without translations the English text in the source is shown.
    let _ = bindtextdomain(DOMAIN, folder);
    let _ = bind_textdomain_codeset(DOMAIN, "UTF-8");
    let _ = textdomain(DOMAIN);
}

/// Translates `text`, then puts `value` where it says `{}`.
pub fn fill(text: &str, value: &str) -> String {
    gettext(text).replace("{}", value)
}

/// The name of an output as people see it.
pub fn device_name(device: &Device) -> String {
    if device.is_laptop() {
        gettext("Laptop Speaker")
    } else {
        device.label.clone()
    }
}

/// The name of a built-in preset as the window shows it.
pub fn preset_name(preset: BuiltIn) -> String {
    match preset {
        BuiltIn::Music => gettext("Music"),
        BuiltIn::Film => gettext("Film"),
        BuiltIn::Podcast => gettext("Podcast"),
        BuiltIn::Flat => gettext("Flat"),
    }
}
