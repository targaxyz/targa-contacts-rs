//! Any text, any options: nothing may panic, and the findings must keep
//! their shape.
//!
//!     cargo +nightly fuzz run find

#![no_main]

use arbitrary::Arbitrary;
use libfuzzer_sys::fuzz_target;
use targa_contacts::{find, find_with, labels, AllowList, Confidence, Kind, Options};

#[derive(Arbitrary, Debug)]
struct Input {
    /// Pieces joined into the text: free text mixed with fragments the
    /// scanners care about, so the fuzzer reaches deep paths quickly.
    pieces: Vec<Piece>,
    phones: bool,
    emails: bool,
    messengers: bool,
    handles: bool,
    floor: u8,
    allow: Vec<String>,
}

#[derive(Arbitrary, Debug)]
enum Piece {
    Text(String),
    Known(u8),
    Digits(u32),
}

const KNOWN: &[&str] = &[
    " ", "\n", "+", "(", ")", "-", ".", ",", "/", ":", "@", "_", " at ", " dot ", "(at)", "[dot]", "arroba", "punto",
    "собака", "точка", "艾特", "点", "one", "oh", "o", "double ", "triple ", "twenty", "hundred", "plus ", "um", "meia",
    "treinta y ", "девятьсот", "一", "幺", "零", "加", "wa", "tg", "whatsapp", "telegram", "signal", "line", "snap",
    "kik me ", "add me on ", "加我", "微信", "v信", "is ", "id: ", "my ", " on ", "call me ", "order ", "wa.me/",
    "t.me/", "https://", "www.", "api.whatsapp.com/send?phone=", "signal.me/#p/", "gmail", "com", "1\u{fe0f}\u{20e3}",
    "１", "٣", "①", "\u{200b}", "é", "😀", "'", "?", "!",
];

fuzz_target!(|input: Input| {
    let mut text = String::new();
    for piece in &input.pieces {
        match piece {
            Piece::Text(free) => text.push_str(free),
            Piece::Known(index) => text.push_str(KNOWN[*index as usize % KNOWN.len()]),
            Piece::Digits(number) => text.push_str(&number.to_string()),
        }
    }
    let options = Options {
        phones: input.phones,
        emails: input.emails,
        messengers: input.messengers,
        handles: input.handles,
        min_confidence: [Confidence::Low, Confidence::Medium, Confidence::High][input.floor as usize % 3],
        allow: AllowList {
            phones: input.allow.clone(),
            emails: input.allow.clone(),
            handles: input.allow.clone(),
            domains: input.allow.clone(),
        },
    };
    let known = labels();
    for found in [find(&text), find_with(&text, &options)] {
        let mut last_end = 0;
        for finding in &found {
            assert_eq!(finding.kind, Kind::Contact);
            assert!(known.contains(&finding.label.as_str()));
            assert!(!finding.reasons.is_empty());
            assert!(finding.reasons.iter().all(|r| !r.code.is_empty() && !r.detail.is_empty()));
            // Sorted, never overlapping, and a real slice of the text.
            let span = finding.span.expect("every finding has a span");
            assert!(span.start >= last_end && span.start < span.end);
            assert!(span.slice(&text).is_some());
            last_end = span.end;
            match finding.label.as_str() {
                "phone" => {
                    let digits = finding.value.strip_prefix('+').unwrap_or(&finding.value);
                    assert!((7..=15).contains(&digits.len()) && digits.bytes().all(|b| b.is_ascii_digit()));
                }
                "email" => {
                    assert_eq!(finding.value.matches('@').count(), 1);
                    assert_eq!(finding.value, finding.value.to_lowercase());
                    assert!(finding.value.is_ascii(), "{finding:?} in {text:?}");
                }
                "handle" => assert!(!finding.value.is_empty() && finding.value.is_ascii() && !finding.value.starts_with('@')),
                _ => assert!(finding.value.is_ascii(), "{finding:?} in {text:?}"),
            }
        }
    }
    for finding in find_with(&text, &options) {
        assert!(finding.confidence >= options.min_confidence);
        let on = match finding.label.as_str() {
            "phone" => options.phones,
            "email" => options.emails,
            "handle" => options.handles,
            _ => options.messengers,
        };
        assert!(on, "{} was turned off", finding.label);
    }
});
