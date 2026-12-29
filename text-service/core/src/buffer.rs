//! What is being typed.
//!
//! The invariant: **resolved kana, then the romaji that has not resolved yet**.
//! The unresolved part is always the trailing run of Latin letters, so nothing
//! else has to remember where it starts. One character here is one character on
//! screen, and backspace drops the last one.
//!
//! A trailing lone `n` stays `n`. Turning it into ん here would leave `hona`
//! unable to become ほな; only `display` and `reading` close it.

use crate::romaji::{accepts, resolve};

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Buffer(String);

impl Buffer {
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn clear(&mut self) {
        self.0.clear();
    }

    pub fn push(&mut self, c: char) {
        if !accepts(c) {
            // A symbol or a digit. It ends the syllable: `hon.` is ほん。
            self.0 = self.display() + c.encode_utf8(&mut [0; 4]);
            return;
        }
        // Resolved again rather than appended to: only the converter knows that
        // `t` and `t` make っt.
        let mut romaji = self.0.split_off(self.pending_start());
        romaji.push(c);
        let resolved = resolve(&romaji);
        self.0 += &resolved.kana;
        self.0 += &resolved.pending;
    }

    pub fn backspace(&mut self) {
        self.0.pop();
    }

    pub fn display(&self) -> String {
        let (kana, romaji) = self.0.split_at(self.pending_start());
        kana.to_owned() + &resolve(romaji).display()
    }

    pub fn reading(&self) -> String {
        let (kana, romaji) = self.0.split_at(self.pending_start());
        kana.to_owned() + &resolve(romaji).reading()
    }

    fn pending_start(&self) -> usize {
        self.0.trim_end_matches(|c: char| c.is_ascii_alphabetic()).len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn typed(keys: &str) -> Buffer {
        let mut buffer = Buffer::default();
        keys.chars().for_each(|c| buffer.push(c));
        buffer
    }

    #[test]
    fn holds_kana_not_keystrokes() {
        for (keys, expected) in [
            ("ohagi", "おはぎ"),
            ("ohag", "おはg"),
            ("kyo", "きょ"),
            ("tte", "って"),
            ("hon", "ほn"),
            ("hona", "ほな"),
            ("honn", "ほん"),
            ("ko-hi-", "こーひー"),
        ] {
            assert_eq!(typed(keys).0, expected, "{keys}");
        }
    }

    #[test]
    fn backspace_deletes_one_character_of_what_is_shown() {
        for (keys, expected) in [
            ("ohagi", "おは"),
            ("kyo", "き"),
            ("tte", "っ"),
            ("aiueo", "あいうえ"),
            ("ohag", "おは"),
            ("hon", "ほ"),
            ("a", ""),
            ("", ""),
        ] {
            let mut buffer = typed(keys);
            buffer.backspace();
            assert_eq!(buffer.display(), expected, "{keys}");
        }
    }

    #[test]
    fn symbols_and_digits_stay_among_the_kana() {
        for (keys, expected) in [
            ("kyou。", "きょう。"),
            ("hon、kyou", "ほん、きょう"),
            ("dai1kai", "だい1かい"),
            ("2026nenn", "2026ねん"),
            ("hon1", "ほん1"),
            ("ka！？", "か！？"),
            ("k。", "k。"),
        ] {
            let buffer = typed(keys);
            assert_eq!(buffer.display(), expected, "{keys}");
            assert_eq!(buffer.reading(), expected, "{keys}");
        }
        let mut buffer = typed("hon。");
        buffer.backspace();
        assert_eq!(buffer.display(), "ほん");
    }

    #[test]
    fn a_trailing_n_closes_only_where_it_is_read() {
        let buffer = typed("hon");
        assert_eq!(buffer.display(), "ほん");
        assert_eq!(buffer.reading(), "ほん");
    }
}
