//! Splits text into tokens: words, digit runs, single Han characters and
//! single symbols, each with its byte range in the original text.
//!
//! The same splitter reads the phrases in the rule files, so a phrase matches
//! text exactly when their tokens are equal.

/// What a token is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    /// A run of letters of one alphabet, lower-cased.
    Word,
    /// A run of decimal digits of any script, as ASCII digits.
    Digits,
    /// One Han character. Chinese is written without spaces, so every
    /// character stands alone and phrases are sequences of them.
    Han,
    /// Any other single character.
    Punct,
}

/// The digits were not all ASCII.
pub(crate) const UNICODE_DIGITS: u8 = 1;
/// Keycap emoji digits.
pub(crate) const KEYCAP: u8 = 2;
/// Circled, superscript and other styled digits.
pub(crate) const STYLED: u8 = 4;

/// One token.
#[derive(Debug, Clone)]
pub(crate) struct Token {
    pub(crate) kind: Kind,
    /// The matching form: lower-case, fullwidth forms folded to ASCII, digits
    /// as ASCII digits.
    pub(crate) text: String,
    /// First byte in the original text.
    pub(crate) start: usize,
    /// One past the last byte in the original text.
    pub(crate) end: usize,
    /// White space stands before the token.
    pub(crate) space: bool,
    /// A line break stands before the token.
    pub(crate) newline: bool,
    /// Bit set of `UNICODE_DIGITS`, `KEYCAP` and `STYLED`.
    pub(crate) flags: u8,
    /// Every character of it is ASCII in the original text; skipped
    /// characters inside it do not count.
    pub(crate) ascii: bool,
}

impl Token {
    /// True for a symbol token that is exactly this character.
    pub(crate) fn is(&self, c: char) -> bool {
        self.kind == Kind::Punct && self.text.starts_with(c)
    }

    /// True for a symbol token that is one of these characters.
    pub(crate) fn is_any(&self, set: &str) -> bool {
        self.kind == Kind::Punct && self.text.chars().next().is_some_and(|c| set.contains(c))
    }
}

/// The code point of zero in every block of decimal digits (Unicode 16). The
/// nine digits after each one follow it in order.
const ZEROS: [u32; 76] = [
    0x30, 0x660, 0x6f0, 0x7c0, 0x966, 0x9e6, 0xa66, 0xae6, 0xb66, 0xbe6, 0xc66, 0xce6, 0xd66, 0xde6, 0xe50, 0xed0,
    0xf20, 0x1040, 0x1090, 0x17e0, 0x1810, 0x1946, 0x19d0, 0x1a80, 0x1a90, 0x1b50, 0x1bb0, 0x1c40, 0x1c50, 0xa620,
    0xa8d0, 0xa900, 0xa9d0, 0xa9f0, 0xaa50, 0xabf0, 0xff10, 0x104a0, 0x10d30, 0x10d40, 0x11066, 0x110f0, 0x11136,
    0x111d0, 0x112f0, 0x11450, 0x114d0, 0x11650, 0x116c0, 0x116d0, 0x116da, 0x11730, 0x118e0, 0x11950, 0x11bf0,
    0x11c50, 0x11d50, 0x11da0, 0x11f50, 0x16130, 0x16a60, 0x16ac0, 0x16b50, 0x16d70, 0x1ccf0, 0x1d7ce, 0x1d7d8,
    0x1d7e2, 0x1d7ec, 0x1d7f6, 0x1e140, 0x1e2f0, 0x1e4f0, 0x1e5f1, 0x1e950, 0x1fbf0,
];

/// Styled digits outside the decimal blocks: first code point, the digit it
/// stands for, how many follow in order.
const STYLED_RUNS: [(u32, u8, u8); 14] = [
    (0xb2, 2, 2),    // ² ³
    (0xb9, 1, 1),    // ¹
    (0x2070, 0, 1),  // ⁰
    (0x2074, 4, 6),  // ⁴ to ⁹
    (0x2080, 0, 10), // ₀ to ₉
    (0x2460, 1, 9),  // ① to ⑨
    (0x2474, 1, 9),  // ⑴ to ⑼
    (0x2488, 1, 9),  // ⒈ to ⒐
    (0x24ea, 0, 1),  // ⓪
    (0x24f5, 1, 9),  // ⓵ to ⓽
    (0x24ff, 0, 1),  // ⓿
    (0x2776, 1, 9),  // ❶ to ❾
    (0x2780, 1, 9),  // ➀ to ➈
    (0x278a, 1, 9),  // ➊ to ➒
];

/// The value of a digit character and how it was written.
pub(crate) fn digit(c: char) -> Option<(u8, u8)> {
    if c.is_ascii_digit() {
        return Some((c as u8 - b'0', 0));
    }
    let code = c as u32;
    if code < 0xb2 {
        return None;
    }
    let block = ZEROS.partition_point(|&zero| zero <= code);
    if block > 0 && code - ZEROS[block - 1] < 10 {
        return Some(((code - ZEROS[block - 1]) as u8, UNICODE_DIGITS));
    }
    STYLED_RUNS
        .iter()
        .find(|&&(first, _, count)| code >= first && code - first < count as u32)
        .map(|&(first, value, _)| (value + (code - first) as u8, STYLED))
}

fn is_han(c: char) -> bool {
    matches!(c as u32, 0x3007 | 0x3400..=0x4dbf | 0x4e00..=0x9fff | 0xf900..=0xfaff | 0x20000..=0x323af)
}

/// Characters that take no room and are skipped: zero-width characters, the
/// soft hyphen, variation selectors and the keycap mark.
pub(crate) fn is_ignored(c: char) -> bool {
    matches!(c as u32, 0xad | 0x200b..=0x200f | 0x2060..=0x2064 | 0xfe00..=0xfe0f | 0xfeff | 0x20e3)
}

/// Fullwidth ASCII forms as their ASCII characters.
fn fold(c: char) -> char {
    match c as u32 {
        0xff01..=0xff5e => char::from_u32(c as u32 - 0xfee0).unwrap_or(c),
        _ => c,
    }
}

/// Splits `text` into tokens. Every byte range is on character boundaries.
pub(crate) fn tokenize(text: &str) -> Vec<Token> {
    let mut tokens: Vec<Token> = Vec::new();
    let mut space = false;
    let mut newline = false;
    // True while the last token can still grow: nothing but skipped
    // characters since it ended.
    let mut open = false;
    for (start, raw) in text.char_indices() {
        let end = start + raw.len_utf8();
        if is_ignored(raw) {
            if open {
                if let Some(last) = tokens.last_mut() {
                    if last.kind == Kind::Digits {
                        if raw == '\u{20e3}' {
                            last.flags |= KEYCAP;
                        }
                        last.end = end;
                    }
                }
            }
            continue;
        }
        if raw.is_whitespace() {
            space = true;
            newline |= matches!(raw, '\n' | '\r' | '\u{2028}' | '\u{2029}');
            open = false;
            continue;
        }
        let c = fold(raw);
        let (kind, value, flags) = if let Some((value, flags)) = digit(raw) {
            (Kind::Digits, Some(value), flags)
        } else if is_han(c) {
            (Kind::Han, None, 0)
        } else if c.is_alphabetic() || (open && matches!(c as u32, 0x300..=0x36f)) {
            (Kind::Word, None, 0)
        } else {
            (Kind::Punct, None, 0)
        };
        let grows = open && matches!(kind, Kind::Word | Kind::Digits) && tokens.last().is_some_and(|t| t.kind == kind);
        if !grows {
            tokens.push(Token {
                kind,
                text: String::new(),
                start,
                end,
                space,
                newline,
                flags: 0,
                ascii: true,
            });
        }
        if let Some(last) = tokens.last_mut() {
            last.end = end;
            last.flags |= flags;
            last.ascii &= raw.is_ascii();
            match value {
                Some(value) => last.text.push((b'0' + value) as char),
                None if kind == Kind::Word => last.text.extend(c.to_lowercase()),
                None => last.text.push(c),
            }
        }
        space = false;
        newline = false;
        open = true;
    }
    tokens
}

/// The matching forms of the tokens of a phrase from a rule file.
pub(crate) fn phrase(text: &str) -> Vec<String> {
    tokenize(text).into_iter().map(|token| token.text).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn texts(text: &str) -> Vec<String> {
        phrase(text)
    }

    #[test]
    fn splits_by_kind() {
        assert_eq!(
            texts("Call ME at 555-0100!"),
            ["call", "me", "at", "555", "-", "0100", "!"]
        );
        assert_eq!(texts("加我v信abc123"), ["加", "我", "v", "信", "abc", "123"]);
        assert_eq!(texts("ＡＢＣ＠１２３"), ["abc", "@", "123"]);
    }

    #[test]
    fn digits_of_any_script() {
        assert_eq!(texts("٩١٢ ۵۵۵ ９１２ 𝟗𝟏𝟐"), ["912", "555", "912", "912"]);
        let keycaps = tokenize("1️⃣2️⃣3️⃣ x");
        assert_eq!(keycaps[0].text, "123");
        assert_eq!(keycaps[0].flags, KEYCAP);
        assert_eq!(&"1️⃣2️⃣3️⃣ x"[keycaps[0].start..keycaps[0].end], "1️⃣2️⃣3️⃣");
        let styled = tokenize("①②③⁴₅");
        assert_eq!(styled[0].text, "12345");
        assert_eq!(styled[0].flags, STYLED);
        assert_eq!(digit('a'), None);
        assert_eq!(digit('一'), None);
    }

    #[test]
    fn spaces_and_skipped_characters() {
        let tokens = tokenize("a\u{200b}b  c\nd");
        assert_eq!(tokens.len(), 3);
        assert_eq!(tokens[0].text, "ab");
        assert!(tokens[1].space && !tokens[1].newline);
        assert!(tokens[2].space && tokens[2].newline);
    }
}
