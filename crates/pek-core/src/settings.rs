//! User settings, persisted as JSON by the app. Unknown or missing fields fall back to defaults,
//! so old settings files keep working when new options appear.

use std::collections::HashSet;

use serde::{Deserialize, Serialize};

use crate::layout::Lang;
use crate::text::fold_str;

/// A word becomes an exception after its correction has been changed back by hand this many times.
pub const REJECTIONS_TO_LEARN: u32 = 3;
/// Only the most recent candidates are remembered.
const MAX_CANDIDATES: usize = 100;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// Master switch: when off, the app passes every key through untouched.
    pub enabled: bool,
    /// Stay silent in games: fullscreen windows and apps that captured the mouse
    /// (an Unreal Engine viewport in Play mode, a shooter...).
    pub pause_in_games: bool,
    /// Interface language: "ru" or "en".
    pub ui_lang: String,
    /// "system", "dark" or "light".
    pub theme: String,
    /// Switch the layout of words typed in the wrong one.
    pub auto_switch: bool,
    /// Fix typos and misspellings.
    pub typo_fix: bool,
    /// 0 = minimum, 1 = balance, 2 = maximum.
    pub typo_level: u8,
    /// Restore «ё» where it is certain.
    pub yo: bool,
    /// Replace the Russian spelling of English terms with the term («кьюб» -> "cube").
    pub translate: bool,
    /// The pairs for that: Russian word, English replacement.
    pub translations: Vec<(String, String)>,
    /// Ready-made sets of terms for the same: 3D graphics, software development.
    pub terms_3d: bool,
    pub terms_dev: bool,
    /// Two quick spaces after a word put a period, like on macOS.
    pub double_space_period: bool,
    /// Start a sentence with a capital letter after . ! ?
    pub capitalize: bool,
    /// A single tap on Shift switches the keyboard layout.
    pub single_shift: bool,
    /// A double tap on Shift converts the last word or the selection.
    pub double_shift: bool,
    /// Pressing both Shift keys toggles automatic switching.
    pub shift_shift: bool,
    pub sounds: bool,
    /// 0..=100.
    pub sound_volume: u8,
    pub autostart: bool,
    /// Executable names (e.g. "keepass.exe") where the app stays silent.
    pub exception_apps: Vec<String>,
    /// Words that are never converted or corrected.
    pub exception_words: Vec<String>,
    /// Words on their way to the exceptions: how many times the user changed our correction
    /// back, most recent last.
    pub rejected_words: Vec<(String, u32)>,
    /// Window size in logical pixels, 0 = default.
    pub window_width: u32,
    pub window_height: u32,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            enabled: true,
            pause_in_games: true,
            ui_lang: "ru".into(),
            theme: "system".into(),
            auto_switch: true,
            typo_fix: true,
            typo_level: 1,
            yo: true,
            translate: true,
            translations: [("кьюб", "cube"), ("пивот", "pivot")].map(|(a, b)| (a.into(), b.into())).to_vec(),
            terms_3d: false,
            terms_dev: false,
            double_space_period: true,
            capitalize: true,
            single_shift: false,
            double_shift: true,
            shift_shift: true,
            sounds: true,
            sound_volume: 50,
            autostart: false,
            exception_apps: ["keepass.exe", "keepassxc.exe", "1password.exe", "bitwarden.exe"]
                .map(String::from)
                .to_vec(),
            exception_words: Vec::new(),
            rejected_words: Vec::new(),
            window_width: 0,
            window_height: 0,
        }
    }
}

impl Settings {
    /// Clamps values that came from a file or the UI into their valid ranges.
    pub fn normalized(mut self) -> Self {
        self.typo_level = self.typo_level.min(2);
        self.sound_volume = self.sound_volume.min(100);
        if self.ui_lang != "en" {
            self.ui_lang = "ru".into();
        }
        if !matches!(self.theme.as_str(), "dark" | "light") {
            self.theme = "system".into();
        }
        for app in &mut self.exception_apps {
            *app = app.trim().to_lowercase();
        }
        let mut seen = HashSet::new();
        self.exception_apps.retain(|a| !a.is_empty() && seen.insert(a.clone()));
        for w in &mut self.exception_words {
            *w = w.trim().to_string();
        }
        let mut seen = HashSet::new();
        self.translations.retain(|(ru, en)| !ru.is_empty() && !en.is_empty() && seen.insert(fold_str(ru)));
        let mut seen = HashSet::new();
        self.exception_words.retain(|w| !w.is_empty() && seen.insert(fold_str(w)));
        self.rejected_words.retain(|(w, _)| !seen.contains(w));
        let extra = self.rejected_words.len().saturating_sub(MAX_CANDIDATES);
        self.rejected_words.drain(..extra);
        self
    }

    /// Adds a word the switcher must not touch. Case and «ё» do not matter.
    pub fn add_exception_word(&mut self, word: &str) {
        let word = word.trim();
        let folded = fold_str(word);
        self.rejected_words.retain(|(w, _)| *w != folded);
        if !word.is_empty() && !self.exception_words.iter().any(|w| fold_str(w) == folded) {
            self.exception_words.push(word.to_string());
        }
    }

    /// Adds a pair, or replaces the one for the same Russian word. The two words may come in
    /// either order. Returns whether the pair makes sense.
    pub fn add_translation(&mut self, a: &str, b: &str) -> bool {
        let russian = |s: &str| s.chars().any(|c| Lang::Ru.is_letter(c));
        let (a, b) = (a.trim(), b.trim());
        let (ru, en) = if russian(a) { (a, b) } else { (b, a) };
        if !russian(ru) || russian(en) || en.is_empty() || ru.contains(char::is_whitespace) {
            return false;
        }
        let pair = (ru.to_string(), en.to_string());
        match self.translations.iter_mut().find(|(w, _)| fold_str(w) == fold_str(ru)) {
            Some(existing) => *existing = pair,
            None => self.translations.push(pair),
        }
        true
    }

    /// Counts a correction the user changed back by hand. Returns whether the word has
    /// become an exception.
    pub fn reject_correction(&mut self, word: &str) -> bool {
        let folded = fold_str(word);
        let known = self.rejected_words.iter().position(|(w, _)| *w == folded);
        let count = 1 + known.map_or(0, |i| self.rejected_words.remove(i).1);
        if count >= REJECTIONS_TO_LEARN {
            self.add_exception_word(word);
            return true;
        }
        self.rejected_words.push((folded, count));
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn third_rejection_makes_an_exception() {
        let mut s = Settings::default();
        assert!(!s.reject_correction("ghbdtn"));
        assert!(!s.reject_correction("teh"));
        assert!(!s.reject_correction("ghbdtn"));
        assert!(s.exception_words.is_empty());
        assert!(s.reject_correction("ghbdtn"));
        assert_eq!(s.exception_words, ["ghbdtn"]);
        assert_eq!(s.rejected_words, [("teh".to_string(), 1)]);
    }

    #[test]
    fn exceptions_are_unique() {
        let mut s = Settings::default();
        for w in ["Ещё", "еще", " ", "foo", "FOO"] {
            s.add_exception_word(w);
        }
        assert_eq!(s.exception_words, ["Ещё", "foo"]);
        s.exception_words = ["a", "b", "A"].map(String::from).to_vec();
        assert_eq!(s.normalized().exception_words, ["a", "b"]);
    }

    #[test]
    fn translations_are_checked_and_replaced() {
        let mut s = Settings { translations: vec![], ..Settings::default() };
        assert!(s.add_translation("кьюб", "box"));
        assert!(s.add_translation(" cube ", "Кьюб"), "either order");
        assert_eq!(s.translations, [("Кьюб".to_string(), "cube".to_string())]);
        for (a, b) in [("кьюб", ""), ("", "cube"), ("cube", "box"), ("кьюб", "куб"), ("два слова", "words")] {
            assert!(!s.add_translation(a, b), "{a} {b}");
        }
        assert_eq!(s.translations.len(), 1);
    }

    #[test]
    fn old_settings_files_load() {
        let s: Settings = serde_json::from_str(r#"{"auto_switch": false}"#).unwrap();
        assert_eq!(s, Settings { auto_switch: false, ..Settings::default() });
    }
}
