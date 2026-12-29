//! What a symbol key gives in kana mode.

/// The JIS 106/109 set, matching the defaults of Microsoft IME.
///
/// Letters are absent because they are the reading, and digits because they
/// stay half width. So is `-`: it has to reach the reading, or コーヒー cannot
/// be typed.
///
/// Only for kana mode. In A every one of these arrives as itself.
pub fn japanese(c: char) -> Option<char> {
    Some(match c {
        '!' => '！',
        '"' => '”',
        '#' => '＃',
        '$' => '＄',
        '%' => '％',
        '&' => '＆',
        '\'' => '’',
        '(' => '（',
        ')' => '）',
        '*' => '＊',
        '+' => '＋',
        ',' => '、',
        '.' => '。',
        '/' => '・',
        ':' => '：',
        ';' => '；',
        '<' => '＜',
        '=' => '＝',
        '>' => '＞',
        '?' => '？',
        '@' => '＠',
        '[' => '「',
        '\\' => '￥',
        ']' => '」',
        '^' => '＾',
        '_' => '＿',
        '`' => '｀',
        '{' => '｛',
        '|' => '｜',
        '}' => '｝',
        '~' => '〜',
        _ => return None,
    })
}

/// The full-width form of a printable ASCII character.
pub fn full_width(c: char) -> Option<char> {
    match c {
        ' ' => Some('\u{3000}'),
        '!'..='~' => char::from_u32(c as u32 + 0xFEE0),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn symbols() {
        let typed: String = "!@^,./[]\\~".chars().filter_map(japanese).collect();
        assert_eq!(typed, "！＠＾、。・「」￥〜");
        for c in "aZ0-".chars() {
            assert_eq!(japanese(c), None, "{c}");
        }
    }

    #[test]
    fn widths() {
        let typed: String = " !09AZaz~".chars().filter_map(full_width).collect();
        assert_eq!(typed, "　！０９ＡＺａｚ～");
        assert_eq!(full_width('あ'), None);
        assert_eq!(full_width('\n'), None);
    }
}
