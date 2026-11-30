//! The command line's own gettext catalog.
//!
//! This deliberately does not use the studio's language setting or catalog:
//! `--lang` / `ZIGZAG_LANG` affect one CLI invocation, and CLI strings are not
//! part of the GUI's `po/zigzag.pot` completeness check. Only the PO parser
//! and named-placeholder formatter are shared with `zigzag::i18n`.

use std::cell::Cell;
use std::collections::HashMap;
use std::sync::LazyLock;
pub(crate) use zigzag::i18n::format;
use zigzag::i18n::parse_po;

static CATALOG: LazyLock<HashMap<&'static str, &'static str>> = LazyLock::new(|| {
    let mut entries = HashMap::new();
    for entry in parse_po(include_str!("../po/cli_zh_Hans.po")) {
        // Like the GUI catalog, ignore the header, fuzzy entries and empty
        // translations. A missing translation falls back to its English key.
        if entry.fuzzy || entry.id.is_empty() || entry.strs.is_empty() {
            continue;
        }
        if entry.strs.iter().any(|s| s.is_empty()) {
            continue;
        }
        let id: &'static str = Box::leak(entry.id.into_boxed_str());
        let translated: &'static str = Box::leak(entry.strs[0].clone().into_boxed_str());
        entries.insert(id, translated);
    }
    entries
});

thread_local! {
    // A CLI is normally single-threaded; keeping this thread-local also lets
    // help/catalog tests switch languages without racing each other.
    static CHINESE: Cell<bool> = const { Cell::new(false) };
}

/// Translate a literal CLI string. English and missing entries return `s`.
pub fn tr(s: &'static str) -> &'static str {
    if !CHINESE.with(Cell::get) {
        return s;
    }
    CATALOG.get(s).copied().unwrap_or(s)
}

/// Select `en` or `zh_Hans`. Return whether the code is supported.
///
/// The caller validates explicit command-line values before getting here so
/// it can issue a clear error; this function is also safe for callers that
/// prefer to fall back to English.
pub fn set(code: &str) -> bool {
    match code {
        "en" => CHINESE.with(|c| c.set(false)),
        "zh_Hans" => CHINESE.with(|c| c.set(true)),
        _ => return false,
    }
    true
}

/// The selected CLI language code.
pub fn language() -> &'static str {
    if CHINESE.with(Cell::get) {
        "zh_Hans"
    } else {
        "en"
    }
}

/// Translate a literal and fill its named placeholders.
///
/// Format numbers before passing them, just as for the GUI's `tr!`: the
/// catalog must not contain Rust formatting specifications.
#[macro_export]
macro_rules! t {
    ($s:literal) => {
        $crate::cli_i18n::tr($s)
    };
    ($s:literal, $($name:ident = $value:expr),+ $(,)?) => {
        $crate::cli_i18n::format(
            $crate::cli_i18n::tr($s),
            &[$((stringify!($name), &(&$value) as &dyn ::std::fmt::Display)),+],
        )
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn english_and_missing_strings_are_the_keys() {
        set("en");
        assert_eq!(tr("wrote {path}"), "wrote {path}");
        assert_eq!(tr("Not in the CLI catalog"), "Not in the CLI catalog");
    }

    #[test]
    fn chinese_and_fallback_can_be_switched() {
        set("zh_Hans");
        assert_eq!(language(), "zh_Hans");
        assert_eq!(tr("Options"), "选项");
        assert_eq!(tr("Not in the CLI catalog"), "Not in the CLI catalog");
        assert!(!set("de"));
        set("en");
        assert_eq!(tr("Options"), "Options");
    }

    #[test]
    fn named_values_work_in_either_language() {
        set("en");
        assert_eq!(t!("wrote {path}", path = "a.pes"), "wrote a.pes");
        set("zh_Hans");
        assert_eq!(t!("wrote {path}", path = "a.pes"), "已写入 a.pes");
        set("en");
    }
}
