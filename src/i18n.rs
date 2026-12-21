//! Language selection: detects the OS language, remembers the user's choice and
//! looks strings up in the generated table (`strings.rs`). Unknown languages fall back to English.

pub use crate::strings::{lookup, K, LANGS};
use std::path::PathBuf;

pub struct I18n {
    /// `None` = follow the system language.
    pub choice: Option<String>,
    /// Resolved language code (always one of `LANGS`).
    pub code: &'static str,
}

fn canonical(tag: &str) -> Option<&'static str> {
    let lower = tag.to_ascii_lowercase();
    let primary = lower.split(['-', '_', '.', '@']).next()?;
    let primary = match primary {
        "nb" | "nn" | "no" => "no",
        p => p,
    };
    LANGS.iter().find(|(c, _)| *c == primary).map(|(c, _)| *c)
}

/// Best match for the operating system's language (first supported entry of `LANGUAGE`, then the locale).
pub fn detect() -> &'static str {
    if let Ok(list) = std::env::var("LANGUAGE") {
        if let Some(c) = list.split(':').find_map(canonical) {
            return c;
        }
    }
    sys_locale::get_locale().as_deref().and_then(canonical).unwrap_or("en")
}

fn config_file() -> Option<PathBuf> {
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("APPDATA").map(PathBuf::from))
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))?;
    Some(base.join("tuxus-boot").join("language"))
}

impl I18n {
    pub fn load() -> Self {
        let choice = config_file()
            .and_then(|p| std::fs::read_to_string(p).ok())
            .map(|s| s.trim().to_string())
            .filter(|s| LANGS.iter().any(|(c, _)| c == s));
        let mut i = Self { choice, code: "en" };
        i.resolve();
        i
    }

    fn resolve(&mut self) {
        self.code = match &self.choice {
            Some(c) => LANGS.iter().find(|(l, _)| l == c).map(|(l, _)| *l).unwrap_or("en"),
            None => detect(),
        };
    }

    /// Select a language (`None` = automatic) and persist the choice.
    pub fn set(&mut self, choice: Option<String>) {
        self.choice = choice;
        self.resolve();
        if let Some(p) = config_file() {
            if let Some(dir) = p.parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            let _ = std::fs::write(p, self.choice.clone().unwrap_or_default());
        }
    }

    pub fn t(&self, k: K) -> &'static str {
        lookup(self.code, k)
    }

    /// Translated string with `{n}` replaced.
    pub fn tn(&self, k: K, n: usize) -> String {
        self.t(k).replace("{n}", &n.to_string())
    }

    pub fn native_name(&self) -> &'static str {
        LANGS.iter().find(|(c, _)| *c == self.code).map(|(_, n)| *n).unwrap_or("English")
    }
}

/// Native name of the language the system would pick.
pub fn detect_name() -> &'static str {
    let c = detect();
    LANGS.iter().find(|(l, _)| *l == c).map(|(_, n)| *n).unwrap_or("English")
}
