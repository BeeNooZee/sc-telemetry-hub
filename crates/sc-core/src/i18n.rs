//! UI language. The source texts are French; `en.txt` holds the English ones.
//!
//! `tr("…")` looks a text up; `trf!("fr {x}", "en {x}")` is `format!` in both languages.
//! The language is per thread: the UI thread, which also ingests the telemetry, sets it.

use std::cell::Cell;
use std::collections::HashMap;
use std::sync::OnceLock;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Lang {
    #[default]
    Fr,
    En,
}

thread_local!(static LANG: Cell<Lang> = const { Cell::new(Lang::Fr) });

pub fn set_lang(l: Lang) {
    LANG.set(l);
}

pub fn lang() -> Lang {
    LANG.get()
}

pub fn is_en() -> bool {
    lang() == Lang::En
}

fn table() -> &'static HashMap<String, String> {
    static TABLE: OnceLock<HashMap<String, String>> = OnceLock::new();
    TABLE.get_or_init(|| {
        include_str!("en.txt")
            .lines()
            .filter(|l| !l.starts_with('#'))
            .filter_map(|l| l.split_once(" => "))
            .map(|(fr, en)| (fr.replace("\\n", "\n"), en.replace("\\n", "\n")))
            .collect()
    })
}

/// True if `fr` has an English text.
pub fn has_translation(fr: &str) -> bool {
    table().contains_key(fr)
}

/// `fr` in the current language (unchanged when there is no translation).
pub fn tr(fr: &'static str) -> &'static str {
    match lang() {
        Lang::Fr => fr,
        Lang::En => table().get(fr).map_or(fr, String::as_str),
    }
}

/// Same as [`tr`] for a text only known at run time.
pub fn tr_dyn(fr: &str) -> String {
    match lang() {
        Lang::Fr => fr.to_string(),
        Lang::En => table().get(fr).map_or(fr, String::as_str).to_string(),
    }
}

/// `format!` with a French and an English format string.
#[macro_export]
macro_rules! trf {
    ($fr:literal, $en:literal $(,)?) => {
        if $crate::i18n::is_en() { format!($en) } else { format!($fr) }
    };
    ($fr:literal, $en:literal, $($arg:tt)*) => {
        if $crate::i18n::is_en() { format!($en, $($arg)*) } else { format!($fr, $($arg)*) }
    };
}
