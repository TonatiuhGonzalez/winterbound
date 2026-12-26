//! Textos en español o inglés.

use std::sync::atomic::{AtomicBool, Ordering};

static ENGLISH: AtomicBool = AtomicBool::new(false);

pub fn english() -> bool {
    ENGLISH.load(Ordering::Relaxed)
}

pub fn set_english(english: bool) {
    ENGLISH.store(english, Ordering::Relaxed);
}

/// El texto en el idioma elegido.
pub fn tr(es: &'static str, en: &'static str) -> &'static str {
    if english() {
        en
    } else {
        es
    }
}
