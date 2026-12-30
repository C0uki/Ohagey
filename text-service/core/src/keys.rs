//! What a key does while the IME is on.
//!
//! In A nothing here is asked: every key reaches the application untouched.

use crate::symbols;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    Idle,
    /// Kana on screen, not settled yet.
    Composing,
    /// The candidates are showing.
    Choosing,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Key {
    /// A Windows virtual key code.
    pub code: u16,
    /// What the key types on this keyboard layout, with the modifiers held.
    pub character: Option<char>,
    /// Whether Shift, Control or Alt is held.
    pub modified: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Move {
    Up,
    Down,
    PageUp,
    PageDown,
    First,
    Last,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    /// The application gets the key, and nothing happens here.
    Pass,
    /// What is being typed is settled, and the application gets the key.
    CommitAndPass,
    /// Taken so that the caret does not leave the text being typed.
    Swallow,
    /// Part of a reading: a letter of it, or a symbol or digit in the middle of
    /// one. If candidates are showing, it settles the chosen one and starts the
    /// next.
    Input(char),
    /// Goes into the document as it is, after the chosen candidate if there is
    /// one: a full-width symbol, digit or letter.
    Insert(char),
    Backspace,
    Convert,
    Commit,
    /// One step back: from the candidates to the kana, and from the kana to
    /// nothing.
    Cancel,
    Move(Move),
    /// Counted from 0, on the page that is showing.
    Choose(usize),
}

impl Action {
    /// Whether the application is kept from seeing the key.
    pub fn takes_key(self) -> bool {
        !matches!(self, Self::Pass | Self::CommitAndPass)
    }
}

const BACKSPACE: u16 = 0x08;
const ENTER: u16 = 0x0D;
const ESCAPE: u16 = 0x1B;
const SPACE: u16 = 0x20;
const PAGE_UP: u16 = 0x21;
const PAGE_DOWN: u16 = 0x22;
const END: u16 = 0x23;
const HOME: u16 = 0x24;
const LEFT: u16 = 0x25;
const UP: u16 = 0x26;
const RIGHT: u16 = 0x27;
const DOWN: u16 = 0x28;
const DIGIT_0: u16 = 0x30;
const DIGIT_9: u16 = 0x39;
const LETTER_A: u16 = 0x41;
const LETTER_Z: u16 = 0x5A;
const NUMPAD_0: u16 = 0x60;
const NUMPAD_9: u16 = 0x69;
const MINUS: u16 = 0xBD;

/// The key that types this character, for one that came without a key: from the
/// touch keyboard, or from a computer that this one is operated from.
pub fn key_for(character: char) -> Option<u16> {
    match character {
        'a'..='z' | 'A'..='Z' | '0'..='9' | ' ' => {
            u16::try_from(u32::from(character.to_ascii_uppercase())).ok()
        }
        '-' => Some(MINUS),
        _ => None,
    }
}

/// `full_width` is the mode that Shift+Space turns on.
pub fn decide(key: Key, phase: Phase, full_width: bool) -> Action {
    let action = match phase {
        Phase::Choosing => choosing(key),
        Phase::Composing => reading(key).or_else(|| composing(key)),
        Phase::Idle => reading(key),
    };
    if let Some(action) = action {
        return action;
    }
    let Some(character) = key.character else {
        return Action::Pass;
    };
    let widened =
        symbols::japanese(character).or_else(|| symbols::full_width(character).filter(|_| full_width));
    let digit = Some(character).filter(|c| c.is_ascii_digit() && !key.modified);
    match (widened, phase) {
        // Only Enter, or going on after a choice, settles anything.
        (_, Phase::Composing) if let Some(typed) = widened.or(digit) => Action::Input(typed),
        (Some(widened), _) => Action::Insert(widened),
        (None, Phase::Idle) => Action::Pass,
        (None, _) => Action::CommitAndPass,
    }
}

/// The keys a reading is made of. With Shift they are capitals, which are
/// English, and with Control they are commands. Neither is a reading.
fn reading(key: Key) -> Option<Action> {
    let is_reading = matches!(key.code, LETTER_A..=LETTER_Z | MINUS) && !key.modified;
    key.character.filter(|_| is_reading).map(Action::Input)
}

fn composing(key: Key) -> Option<Action> {
    Some(match key.code {
        SPACE => Action::Convert,
        ENTER => Action::Commit,
        ESCAPE => Action::Cancel,
        BACKSPACE => Action::Backspace,
        LEFT | RIGHT | UP | DOWN | PAGE_UP | PAGE_DOWN | HOME | END => Action::Swallow,
        _ => return None,
    })
}

fn choosing(key: Key) -> Option<Action> {
    let nth = |digit: u16| Action::Choose(usize::from((digit + 9) % 10));
    Some(match key.code {
        SPACE | DOWN => Action::Move(Move::Down),
        UP => Action::Move(Move::Up),
        PAGE_UP => Action::Move(Move::PageUp),
        PAGE_DOWN => Action::Move(Move::PageDown),
        HOME => Action::Move(Move::First),
        END => Action::Move(Move::Last),
        ENTER => Action::Commit,
        ESCAPE | BACKSPACE => Action::Cancel,
        // 1 is the first and 0 the tenth.
        DIGIT_0..=DIGIT_9 if !key.modified => nth(key.code - DIGIT_0),
        NUMPAD_0..=NUMPAD_9 => nth(key.code - NUMPAD_0),
        _ => return reading(key),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use Phase::{Choosing, Composing, Idle};

    const fn key(code: u16, character: char) -> Key {
        Key { code, character: Some(character), modified: false }
    }

    const fn shifted(code: u16, character: char) -> Key {
        Key { code, character: Some(character), modified: true }
    }

    const fn silent(code: u16) -> Key {
        Key { code, character: None, modified: false }
    }

    const A: Key = key(LETTER_A, 'a');

    fn action(key: Key, phase: Phase) -> Action {
        decide(key, phase, false)
    }

    #[test]
    fn letters_and_the_long_vowel_mark_are_the_reading() {
        for phase in [Idle, Composing, Choosing] {
            assert_eq!(action(A, phase), Action::Input('a'));
            assert_eq!(action(key(MINUS, '-'), phase), Action::Input('-'));
        }
    }

    #[test]
    fn capitals_and_shortcuts_belong_to_the_application() {
        let copy = shifted(0x43, '\u{3}');
        assert_eq!(action(shifted(LETTER_A, 'A'), Idle), Action::Pass);
        assert_eq!(action(shifted(LETTER_A, 'A'), Composing), Action::CommitAndPass);
        assert_eq!(action(copy, Idle), Action::Pass);
        assert_eq!(action(copy, Composing), Action::CommitAndPass);
    }

    #[test]
    fn symbols_widen_and_digits_do_not() {
        for phase in [Idle, Choosing] {
            assert_eq!(action(shifted(0x31, '!'), phase), Action::Insert('！'));
            assert_eq!(action(key(0xBE, '.'), phase), Action::Insert('。'));
        }
        assert_eq!(action(key(0x31, '1'), Idle), Action::Pass);
    }

    #[test]
    fn symbols_and_digits_settle_nothing() {
        assert_eq!(action(shifted(0x31, '!'), Composing), Action::Input('！'));
        assert_eq!(action(key(0xBE, '.'), Composing), Action::Input('。'));
        assert_eq!(action(key(0x31, '1'), Composing), Action::Input('1'));
        assert_eq!(decide(key(0x31, '1'), Composing, true), Action::Input('１'));
        assert_eq!(action(shifted(0x31, '1'), Composing), Action::CommitAndPass, "Control+1");
    }

    #[test]
    fn full_width_mode_widens_the_rest() {
        assert_eq!(decide(key(0x31, '1'), Idle, true), Action::Insert('１'));
        assert_eq!(decide(key(SPACE, ' '), Idle, true), Action::Insert('　'));
        assert_eq!(decide(shifted(LETTER_A, 'A'), Idle, true), Action::Insert('Ａ'));
        assert_eq!(decide(A, Idle, true), Action::Input('a'), "still the reading");
        assert_eq!(decide(key(SPACE, ' '), Composing, true), Action::Convert);
        assert_eq!(decide(key(ENTER, '\r'), Idle, true), Action::Pass);
    }

    #[test]
    fn editing_keys_do_nothing_until_something_is_typed() {
        for key in
            [key(SPACE, ' '), key(ENTER, '\r'), key(ESCAPE, '\u{1b}'), key(BACKSPACE, '\u{8}'), silent(LEFT)]
        {
            assert_eq!(action(key, Idle), Action::Pass, "{key:?}");
        }
        assert_eq!(action(key(SPACE, ' '), Composing), Action::Convert);
        assert_eq!(action(key(ENTER, '\r'), Composing), Action::Commit);
        assert_eq!(action(key(ESCAPE, '\u{1b}'), Composing), Action::Cancel);
        assert_eq!(action(key(BACKSPACE, '\u{8}'), Composing), Action::Backspace);
        assert_eq!(action(silent(LEFT), Composing), Action::Swallow);
    }

    #[test]
    fn choosing_from_the_candidates() {
        for (code, expected) in [
            (SPACE, Action::Move(Move::Down)),
            (DOWN, Action::Move(Move::Down)),
            (UP, Action::Move(Move::Up)),
            (PAGE_DOWN, Action::Move(Move::PageDown)),
            (HOME, Action::Move(Move::First)),
            (ENTER, Action::Commit),
            (ESCAPE, Action::Cancel),
            (BACKSPACE, Action::Cancel),
            (DIGIT_0 + 1, Action::Choose(0)),
            (DIGIT_9, Action::Choose(8)),
            (DIGIT_0, Action::Choose(9)),
            (NUMPAD_0 + 3, Action::Choose(2)),
        ] {
            assert_eq!(action(silent(code), Choosing), expected, "{code:#x}");
        }
    }

    #[test]
    fn a_modifier_alone_changes_nothing() {
        for phase in [Idle, Composing, Choosing] {
            assert_eq!(action(Key { code: 0x10, character: None, modified: true }, phase), Action::Pass);
        }
    }

    #[test]
    fn a_character_without_a_key() {
        for (character, code) in
            [('a', LETTER_A), ('Z', LETTER_Z), ('0', DIGIT_0), (' ', SPACE), ('-', MINUS)]
        {
            assert_eq!(key_for(character), Some(code), "{character}");
        }
        assert_eq!(key_for('漢'), None);
        assert_eq!(key_for('!'), None);
    }

    #[test]
    fn what_the_application_sees() {
        assert!(!Action::Pass.takes_key() && !Action::CommitAndPass.takes_key());
        assert!(Action::Swallow.takes_key() && Action::Insert('！').takes_key());
    }
}
