//! The app speaks Spanish on a Spanish Windows and English everywhere else.
use std::sync::OnceLock;
use windows::Win32::Globalization::GetUserDefaultUILanguage;

const SPANISH: u16 = 0x0A;

/// Language code of the interface: "es" or "en".
pub fn code() -> &'static str {
    static CODE: OnceLock<&str> = OnceLock::new();
    // The low 10 bits hold the primary language, whatever the region.
    CODE.get_or_init(|| if unsafe { GetUserDefaultUILanguage() } & 0x3FF == SPANISH { "es" } else { "en" })
}

pub fn tr<'a>(en: &'a str, es: &'a str) -> &'a str {
    if code() == "es" {
        es
    } else {
        en
    }
}
