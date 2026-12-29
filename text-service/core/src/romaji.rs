//! Romaji to kana.
//!
//! The engine converts *readings* and expects hiragana, so this happens here.

/// Longest match wins, so `kya` beats `ka`. Several spellings give the same
/// kana on purpose: people type `si` and `shi`, `tu` and `tsu`, `zi` and `ji`.
#[rustfmt::skip]
const RULES: &[(&str, &str)] = &[
    // youon and other three-letter forms
    ("kya", "きゃ"), ("kyi", "きぃ"), ("kyu", "きゅ"), ("kye", "きぇ"), ("kyo", "きょ"),
    ("gya", "ぎゃ"), ("gyi", "ぎぃ"), ("gyu", "ぎゅ"), ("gye", "ぎぇ"), ("gyo", "ぎょ"),
    ("sha", "しゃ"), ("shu", "しゅ"), ("she", "しぇ"), ("sho", "しょ"), ("shi", "し"),
    ("sya", "しゃ"), ("syi", "しぃ"), ("syu", "しゅ"), ("sye", "しぇ"), ("syo", "しょ"),
    ("ja", "じゃ"), ("ju", "じゅ"), ("je", "じぇ"), ("jo", "じょ"), ("ji", "じ"),
    ("jya", "じゃ"), ("jyi", "じぃ"), ("jyu", "じゅ"), ("jye", "じぇ"), ("jyo", "じょ"),
    ("zya", "じゃ"), ("zyi", "じぃ"), ("zyu", "じゅ"), ("zye", "じぇ"), ("zyo", "じょ"),
    ("cha", "ちゃ"), ("chu", "ちゅ"), ("che", "ちぇ"), ("cho", "ちょ"), ("chi", "ち"),
    ("cya", "ちゃ"), ("cyi", "ちぃ"), ("cyu", "ちゅ"), ("cye", "ちぇ"), ("cyo", "ちょ"),
    ("tya", "ちゃ"), ("tyi", "ちぃ"), ("tyu", "ちゅ"), ("tye", "ちぇ"), ("tyo", "ちょ"),
    ("tsu", "つ"),
    ("dya", "ぢゃ"), ("dyi", "ぢぃ"), ("dyu", "ぢゅ"), ("dye", "ぢぇ"), ("dyo", "ぢょ"),
    ("nya", "にゃ"), ("nyi", "にぃ"), ("nyu", "にゅ"), ("nye", "にぇ"), ("nyo", "にょ"),
    ("hya", "ひゃ"), ("hyi", "ひぃ"), ("hyu", "ひゅ"), ("hye", "ひぇ"), ("hyo", "ひょ"),
    ("bya", "びゃ"), ("byi", "びぃ"), ("byu", "びゅ"), ("bye", "びぇ"), ("byo", "びょ"),
    ("pya", "ぴゃ"), ("pyi", "ぴぃ"), ("pyu", "ぴゅ"), ("pye", "ぴぇ"), ("pyo", "ぴょ"),
    ("mya", "みゃ"), ("myi", "みぃ"), ("myu", "みゅ"), ("mye", "みぇ"), ("myo", "みょ"),
    ("rya", "りゃ"), ("ryi", "りぃ"), ("ryu", "りゅ"), ("rye", "りぇ"), ("ryo", "りょ"),
    ("fya", "ふゃ"), ("fyu", "ふゅ"), ("fyo", "ふょ"),
    ("vya", "ゔゃ"), ("vyu", "ゔゅ"), ("vyo", "ゔょ"),
    // small kana
    ("xya", "ゃ"), ("xyu", "ゅ"), ("xyo", "ょ"),
    ("lya", "ゃ"), ("lyu", "ゅ"), ("lyo", "ょ"),
    ("xtsu", "っ"), ("ltsu", "っ"), ("xtu", "っ"), ("ltu", "っ"),
    ("xwa", "ゎ"), ("lwa", "ゎ"),
    ("xa", "ぁ"), ("xi", "ぃ"), ("xu", "ぅ"), ("xe", "ぇ"), ("xo", "ぉ"),
    ("la", "ぁ"), ("li", "ぃ"), ("lu", "ぅ"), ("le", "ぇ"), ("lo", "ぉ"),
    // two-letter forms
    ("ka", "か"), ("ki", "き"), ("ku", "く"), ("ke", "け"), ("ko", "こ"),
    ("ga", "が"), ("gi", "ぎ"), ("gu", "ぐ"), ("ge", "げ"), ("go", "ご"),
    ("sa", "さ"), ("si", "し"), ("su", "す"), ("se", "せ"), ("so", "そ"),
    ("za", "ざ"), ("zi", "じ"), ("zu", "ず"), ("ze", "ぜ"), ("zo", "ぞ"),
    ("ta", "た"), ("ti", "ち"), ("tu", "つ"), ("te", "て"), ("to", "と"),
    ("da", "だ"), ("di", "ぢ"), ("du", "づ"), ("de", "で"), ("do", "ど"),
    ("na", "な"), ("ni", "に"), ("nu", "ぬ"), ("ne", "ね"), ("no", "の"),
    ("ha", "は"), ("hi", "ひ"), ("hu", "ふ"), ("he", "へ"), ("ho", "ほ"),
    ("ba", "ば"), ("bi", "び"), ("bu", "ぶ"), ("be", "べ"), ("bo", "ぼ"),
    ("pa", "ぱ"), ("pi", "ぴ"), ("pu", "ぷ"), ("pe", "ぺ"), ("po", "ぽ"),
    ("fa", "ふぁ"), ("fi", "ふぃ"), ("fu", "ふ"), ("fe", "ふぇ"), ("fo", "ふぉ"),
    ("ma", "ま"), ("mi", "み"), ("mu", "む"), ("me", "め"), ("mo", "も"),
    ("ya", "や"), ("yu", "ゆ"), ("yo", "よ"), ("yi", "い"), ("ye", "いぇ"),
    ("ra", "ら"), ("ri", "り"), ("ru", "る"), ("re", "れ"), ("ro", "ろ"),
    ("wa", "わ"), ("wo", "を"), ("wi", "うぃ"), ("we", "うぇ"), ("wu", "う"),
    ("va", "ゔぁ"), ("vi", "ゔぃ"), ("vu", "ゔ"), ("ve", "ゔぇ"), ("vo", "ゔぉ"),
    // single letters
    ("a", "あ"), ("i", "い"), ("u", "う"), ("e", "え"), ("o", "お"),
    ("-", "ー"), (",", "、"), (".", "。"), ("/", "・"),
    ("[", "「"), ("]", "」"),
];

/// The longest romaji in the table: `xtsu`.
const LONGEST_RULE: usize = 4;

/// Romaji, resolved as far as it goes.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Resolved {
    pub kana: String,
    /// What is still in the middle of a syllable: `k`, `ky`, a lone `n`.
    pub pending: String,
}

impl Resolved {
    /// What to send the engine. A trailing lone `n` closes to ん, because
    /// somebody who typed `hon` means ほん. Any other unfinished romaji is
    /// dropped: `ky` is not a reading.
    pub fn reading(self) -> String {
        if self.pending == "n" { self.kana + "ん" } else { self.kana }
    }

    /// What to show: the kana, and any romaji still in the middle of a
    /// syllable.
    pub fn display(self) -> String {
        if self.pending == "n" { self.kana + "ん" } else { self.kana + &self.pending }
    }
}

/// Whether this can be part of romaji at all.
pub fn accepts(c: char) -> bool {
    c.is_ascii_alphabetic() || matches!(c, '-' | ',' | '.' | '/' | '[' | ']' | '\'')
}

fn is_vowel(c: char) -> bool {
    matches!(c, 'a' | 'i' | 'u' | 'e' | 'o')
}

fn lookup(romaji: &str) -> Option<&'static str> {
    RULES.iter().find(|(from, _)| *from == romaji).map(|(_, to)| *to)
}

/// `ky` can still become `kya`. `qz` cannot become anything.
fn can_grow(romaji: &str) -> bool {
    RULES.iter().any(|(from, _)| from.len() > romaji.len() && from.starts_with(romaji))
}

/// Resolves romaji, ignoring case and whatever `accepts` refuses.
///
/// Always given the whole of it rather than one keystroke at a time: `n` cannot
/// be decided without seeing what follows.
pub fn resolve(romaji: &str) -> Resolved {
    // ASCII from here on, so a byte is a character.
    let romaji: String = romaji.chars().filter(|c| accepts(*c)).map(|c| c.to_ascii_lowercase()).collect();
    let at = |i: usize| romaji.as_bytes().get(i).map(|b| *b as char);

    let mut kana = String::new();
    let mut i = 0;
    while let Some(c) = at(i) {
        let next = at(i + 1);

        if c == 'n' {
            match next {
                // `nn` is ん and takes both letters, unless the second starts a
                // syllable: `sannin` is さんにん, not さんいん.
                Some('n') => {
                    kana.push('ん');
                    let starts_syllable = at(i + 2).is_some_and(|c| is_vowel(c) || c == 'y');
                    i += if starts_syllable { 1 } else { 2 };
                    continue;
                }
                // The apostrophe is there only to end the syllable.
                Some('\'') => {
                    kana.push('ん');
                    i += 2;
                    continue;
                }
                Some(next) if !is_vowel(next) && next != 'y' => {
                    kana.push('ん');
                    i += 1;
                    continue;
                }
                // な, にゃ, or not known yet.
                _ => {}
            }
        } else if c.is_ascii_lowercase() && !is_vowel(c) && next == Some(c) {
            kana.push('っ');
            i += 1;
            continue;
        }

        let tail = &romaji[i..];
        let longest = (1..=tail.len().min(LONGEST_RULE)).rev().find_map(|n| Some((n, lookup(&tail[..n])?)));
        if let Some((length, found)) = longest {
            kana.push_str(found);
            i += length;
        } else if can_grow(tail) {
            return Resolved { kana, pending: tail.to_owned() };
        } else {
            // A stray letter must not spoil everything typed after it.
            i += 1;
        }
    }
    Resolved { kana, pending: String::new() }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reads(romaji: &str, expected: &str) {
        assert_eq!(resolve(romaji).reading(), expected, "{romaji}");
    }

    #[test]
    fn basic() {
        reads("aiueo", "あいうえお");
        reads("kakikukeko", "かきくけこ");
        reads("henkan", "へんかん");
        reads("nihongo", "にほんご");
    }

    #[test]
    fn spellings_that_must_agree() {
        for (a, b, kana) in [
            ("si", "shi", "し"),
            ("ti", "chi", "ち"),
            ("tu", "tsu", "つ"),
            ("hu", "fu", "ふ"),
            ("zi", "ji", "じ"),
        ] {
            reads(a, kana);
            reads(b, kana);
        }
    }

    #[test]
    fn youon() {
        reads("kyo", "きょ");
        reads("sha", "しゃ");
        reads("sya", "しゃ");
        reads("ja", "じゃ");
        reads("jya", "じゃ");
        reads("zya", "じゃ");
        reads("cha", "ちゃ");
        reads("ryuu", "りゅう");
    }

    #[test]
    fn sokuon() {
        reads("kka", "っか");
        reads("itte", "いって");
        reads("gakkou", "がっこう");
        reads("issho", "いっしょ");
        reads("xtu", "っ");
        reads("ltu", "っ");
    }

    #[test]
    fn the_letter_n() {
        reads("n", "ん");
        reads("nn", "ん");
        reads("hon", "ほん");
        reads("honn", "ほん");
        reads("n'", "ん");
        // It must not swallow a following vowel or y.
        reads("na", "な");
        reads("nya", "にゃ");
        reads("hona", "ほな");
        reads("honya", "ほにゃ");
        // A consonant closes it.
        reads("nka", "んか");
        reads("sannin", "さんにん");
        reads("kanji", "かんじ");
    }

    #[test]
    fn small_kana_punctuation_and_case() {
        reads("xya", "ゃ");
        reads("la", "ぁ");
        reads("ra-men", "らーめん");
        reads("aa.", "ああ。");
        reads("KA", "か");
        reads("Henkan", "へんかん");
    }

    #[test]
    fn a_stray_letter_does_not_spoil_the_rest() {
        reads("qka", "か");
        assert!(!accepts('1'));
    }

    #[test]
    fn display_and_reading_differ_only_mid_syllable() {
        for (romaji, display, reading) in [
            ("k", "k", ""),
            ("ky", "ky", ""),
            ("kyo", "きょ", "きょ"),
            ("henk", "へんk", "へん"),
            ("hon", "ほん", "ほん"),
            ("hona", "ほな", "ほな"),
        ] {
            assert_eq!(resolve(romaji).display(), display, "{romaji}");
            reads(romaji, reading);
        }
    }
}
