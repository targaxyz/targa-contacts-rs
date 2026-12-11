//! Phone numbers: digits, number words, or both, with separators between.
//!
//! The scanner reads maximal runs of number atoms (a digit token, a number
//! word, "double five", "(912)") joined by spaces and separators, then
//! decides from the shape of the run whether honest text looks like that.
//! Every token is read a bounded number of times.

use crate::rules::{What, NOT_AFTER};
use crate::scan::{Candidate, Level, Near, Scan, CONTACT_CUES};
use crate::token::{Kind, KEYCAP, STYLED, UNICODE_DIGITS};

const SPACE: u8 = 1;
const HYPHEN: u8 = 2;
const DOT: u8 = 4;
const COMMA: u8 = 8;
const OTHER: u8 = 16;
const SLASH: u8 = 32;

/// The most digits kept; a longer run is no phone number.
const MAX_DIGITS: usize = 40;

#[derive(Debug)]
struct Atom {
    digits: String,
    /// Written as a word or a Han numeral.
    word: bool,
    /// Counts only next to other number atoms: "oh", "o".
    weak: bool,
    /// Stood in round brackets.
    paren: bool,
    from: usize,
    to: usize,
}

/// One run of number atoms.
#[derive(Debug)]
pub(crate) struct Run {
    /// Token range.
    pub(crate) from: usize,
    pub(crate) to: usize,
    /// Byte range.
    pub(crate) start: usize,
    pub(crate) end: usize,
    /// The digits, with a leading "+" when one was written.
    pub(crate) value: String,
    /// How sure, before the words around are taken into account.
    pub(crate) level: Level,
    /// It has the length and shape a phone number can have.
    pub(crate) plausible: bool,
    pub(crate) reasons: Vec<&'static str>,
}

struct Reader<'s, 'a> {
    scan: &'s Scan<'a>,
}

impl Reader<'_, '_> {
    /// A number word at token `at`: its digits, the token after it, whether
    /// it is weak. Handles "twenty three" and "treinta y cuatro".
    fn word(&self, at: usize) -> Option<(String, usize, bool)> {
        let (tokens, rules) = (&self.scan.tokens, self.scan.rules);
        let token = tokens.get(at)?;
        if !matches!(token.kind, Kind::Word | Kind::Han) {
            return None;
        }
        if let Some((tens, len)) = rules.find(tokens, at, |w| match w {
            What::Tens(digit) => Some(*digit),
            _ => None,
        }) {
            let after = at + len;
            let mut unit = after;
            if tokens.get(unit).is_some_and(|t| t.is('-')) {
                unit += 1;
            } else if let Some(len) = rules.is(tokens, unit, &What::Connector) {
                unit += len;
            }
            let found = rules.find(tokens, unit, |w| match w {
                What::Digit { digits, .. } if digits.len() == 1 && digits != "0" => Some(digits),
                _ => None,
            });
            if let Some((digits, len)) = found {
                return Some((format!("{tens}{digits}"), unit + len, false));
            }
            return Some((format!("{tens}0"), after, false));
        }
        let (found, len) = rules.find(tokens, at, |w| match w {
            What::Digit { digits, weak } => Some((digits, *weak)),
            _ => None,
        })?;
        Some((found.0.clone(), at + len, found.1))
    }

    /// A strong one-word number at `at`.
    fn plain_word(&self, at: usize) -> Option<(String, usize)> {
        let tokens = &self.scan.tokens;
        tokens.get(at).filter(|t| matches!(t.kind, Kind::Word | Kind::Han))?;
        let (digits, len) = self.scan.rules.find(tokens, at, |w| match w {
            What::Digit { digits, weak: false } => Some(digits),
            _ => None,
        })?;
        Some((digits.clone(), at + len))
    }

    /// The two digits that follow a hundred: "twelve" in "nine hundred twelve".
    fn two_digits(&self, at: usize) -> Option<(String, usize)> {
        self.word(at)
            .filter(|(digits, _, _)| digits.len() == 2)
            .map(|(digits, next, _)| (digits, next))
    }

    /// One number atom at token `at`: digits, written as a word, weak, the
    /// token after it, how the digits were written.
    fn atom(&self, at: usize) -> Option<(String, bool, bool, usize, u8)> {
        let (tokens, rules) = (&self.scan.tokens, self.scan.rules);
        let token = tokens.get(at)?;
        match token.kind {
            Kind::Punct => None,
            Kind::Digits => {
                // "abc123", "4k", "2nd": part of a word, not a number.
                // "six4six" is fine: the word is itself a number.
                let before = at > 0
                    && !token.space
                    && tokens[at - 1].kind == Kind::Word
                    && self.plain_word(at - 1).map_or(true, |(_, next)| next != at);
                let after = tokens.get(at + 1).is_some_and(|t| !t.space && t.kind == Kind::Word)
                    && self.plain_word(at + 1).is_none();
                (!before && !after).then(|| (token.text.clone(), false, false, at + 1, token.flags))
            }
            Kind::Word | Kind::Han => {
                if let Some((times, len)) = rules.find(tokens, at, |w| match w {
                    What::Multiplier(times) => Some(*times),
                    _ => None,
                }) {
                    let next = at + len;
                    let single = match tokens.get(next) {
                        Some(t) if t.kind == Kind::Digits && t.text.len() == 1 => Some((t.text.clone(), next + 1)),
                        Some(_) => self.word(next).filter(|w| w.0.len() == 1).map(|w| (w.0, w.1)),
                        None => None,
                    };
                    let (digit, next) = single?;
                    return Some((digit.repeat(times as usize), true, false, next, 0));
                }
                if let Some((hundreds, len)) = rules.find(tokens, at, |w| match w {
                    What::Hundreds(digit) => Some(*digit),
                    _ => None,
                }) {
                    let next = at + len;
                    return Some(match self.two_digits(next) {
                        Some((two, next)) => (format!("{hundreds}{two}"), true, false, next, 0),
                        None => (format!("{hundreds}00"), true, false, next, 0),
                    });
                }
                let (digits, next, weak) = self.word(at)?;
                if digits.len() == 1 {
                    if let Some(len) = rules.is(tokens, next, &What::HundredWord) {
                        let next = next + len;
                        return Some(match self.two_digits(next) {
                            Some((two, next)) => (format!("{digits}{two}"), true, false, next, 0),
                            None => (format!("{digits}00"), true, false, next, 0),
                        });
                    }
                }
                Some((digits, true, weak, next, 0))
            }
        }
    }

    /// An atom, or an atom in round brackets, at token `at`.
    fn group(&self, at: usize) -> Option<(Atom, u8)> {
        let tokens = &self.scan.tokens;
        if tokens.get(at).is_some_and(|t| t.is('(')) {
            let (digits, word, weak, next, flags) = self.atom(at + 1)?;
            if !tokens.get(next).is_some_and(|t| t.is(')')) {
                return None;
            }
            return Some((
                Atom {
                    digits,
                    word,
                    weak,
                    paren: true,
                    from: at,
                    to: next + 1,
                },
                flags,
            ));
        }
        let (digits, word, weak, next, flags) = self.atom(at)?;
        Some((
            Atom {
                digits,
                word,
                weak,
                paren: false,
                from: at,
                to: next,
            },
            flags,
        ))
    }

    /// Reads the run that starts at token `at`. Gives the run, when there is
    /// one, and the token to go on from, which is always past `at`.
    fn run(&self, at: usize) -> (Option<Run>, usize) {
        let (tokens, rules) = (&self.scan.tokens, self.scan.rules);
        let mut plus = false;
        let mut cursor = at;
        if tokens[at].is('+') {
            // "+1", not "1+1" and not "C++".
            let math = at > 0 && !tokens[at].space && matches!(tokens[at - 1].kind, Kind::Digits | Kind::Word);
            if math || !self.scan.glued(at + 1) {
                return (None, at + 1);
            }
            plus = true;
            cursor += 1;
        } else if let Some(len) = rules.is(tokens, at, &What::Plus) {
            if self.group(at + len).is_some() {
                plus = true;
                cursor += len;
            }
        }
        let mut atoms: Vec<Atom> = Vec::new();
        let mut gaps: Vec<u8> = Vec::new();
        let mut flags = 0u8;
        let mut next = self.group(cursor);
        while let Some((atom, atom_flags)) = next.take() {
            cursor = atom.to;
            flags |= atom_flags;
            atoms.push(atom);
            // Separators, then another atom, or the run ends here.
            let mut ahead = cursor;
            let mut gap = 0u8;
            while let Some(token) = tokens.get(ahead) {
                if token.newline || ahead - cursor >= 3 {
                    break;
                }
                let bit = match token.text.chars().next() {
                    _ if token.kind != Kind::Punct => break,
                    Some('-' | '\u{2010}'..='\u{2015}') => HYPHEN,
                    Some('.') => DOT,
                    Some(',') => COMMA,
                    Some('/') => SLASH,
                    Some('\u{b7}' | '\u{2022}' | '_' | '*' | '|' | '~') => OTHER,
                    _ => break,
                };
                gap |= bit | if token.space { SPACE } else { 0 };
                ahead += 1;
            }
            let Some(token) = tokens.get(ahead) else { break };
            if token.newline {
                break;
            }
            if token.space {
                gap |= SPACE;
            }
            let Some((following, following_flags)) = self.group(ahead) else {
                break;
            };
            // "call after 6, (212) 555-0187" and "912 555 0100. 2024 was...": a
            // comma or a full stop followed by a space ends the run, unless
            // words or single digits are being listed.
            let last = &atoms[atoms.len() - 1];
            let single = |a: &Atom| !a.word && a.digits.len() == 1;
            let breaks = gap & SPACE != 0 && gap & (COMMA | DOT) != 0;
            if breaks && !(last.word || following.word || (single(last) && single(&following))) {
                break;
            }
            gaps.push(gap);
            next = Some((following, following_flags));
        }
        let consumed = cursor.max(at + 1);
        // "oh" and "o" count only inside a number written in words: "555 0100
        // oh and..." ends at the last digit.
        while atoms.len() > 1 && atoms[atoms.len() - 1].weak && !atoms[atoms.len() - 2].word {
            atoms.pop();
            gaps.pop();
        }
        if atoms.len() == 1 && atoms[0].weak {
            atoms.clear();
        }
        while atoms.len() > 1 && atoms[0].weak && !atoms[1].word {
            atoms.remove(0);
            gaps.remove(0);
        }
        let (Some(first), Some(last)) = (atoms.first(), atoms.last()) else {
            return (None, consumed);
        };
        let from = if plus { at } else { first.from };
        let to = last.to;
        let mut digits = String::new();
        for atom in &atoms {
            if digits.len() + atom.digits.len() > MAX_DIGITS {
                return (None, consumed);
            }
            digits.push_str(&atom.digits);
        }
        let dead = self.dead(from, to);
        let (level, plausible, reasons) = if dead {
            (0, false, Vec::new())
        } else {
            classify(&atoms, &gaps, &digits, plus, flags)
        };
        let run = Run {
            from,
            to,
            start: tokens[from].start,
            end: tokens[to - 1].end,
            value: if plus { format!("+{digits}") } else { digits },
            level,
            plausible,
            reasons,
        };
        (Some(run), consumed)
    }

    /// True when what stands right before or after says this is a price, a
    /// part of a longer code, a time, a measurement.
    fn dead(&self, from: usize, to: usize) -> bool {
        let scan = self.scan;
        let tokens = &scan.tokens;
        const MONEY: &str = "$€£¥₽₹₩₴₺";
        if from > 0 {
            let before = &tokens[from - 1];
            if before.is_any(MONEY) || before.is_any("#№") {
                return true;
            }
            if scan.glued(from) {
                if before.kind == Kind::Word || before.is_any("=/\\_@%&?^") {
                    return true;
                }
                // "v1.2345678", "AB-1234567", "10:30": the end of a longer thing.
                let glued_to = |kinds: &[Kind]| from >= 2 && !before.space && kinds.contains(&tokens[from - 2].kind);
                if (before.is_any(".,-'") && glued_to(&[Kind::Word, Kind::Digits]))
                    || (before.is(':') && glued_to(&[Kind::Digits]))
                {
                    return true;
                }
            }
        }
        if let Some(after) = tokens.get(to) {
            if after.is_any(MONEY) || after.is_any("%°") {
                return true;
            }
            if !after.space {
                if after.kind == Kind::Word || after.is_any("/=_@#^") {
                    return true;
                }
                let joined = tokens
                    .get(to + 1)
                    .is_some_and(|t| !t.space && matches!(t.kind, Kind::Word | Kind::Digits));
                if after.is_any(".,:-") && joined {
                    return true;
                }
            }
            if scan.starts(to) & NOT_AFTER != 0 {
                return true;
            }
        }
        false
    }
}

fn is_year(digits: &str) -> bool {
    digits.len() == 4 && (digits.starts_with("19") || digits.starts_with("20"))
}

/// Counting up or down, or steps of a fixed size: "1 2 3 4 5", "10 9 8 7",
/// "5 10 15 20 25 30", or lottery-like numbers in rising order.
fn is_sequence(atoms: &[Atom]) -> bool {
    let values: Vec<i64> = atoms.iter().map(|a| a.digits.parse().unwrap_or(0)).collect();
    let mut same_step = 1usize;
    let mut rising = 1usize;
    let mut best_unit = 1usize;
    let mut best_step = 1usize;
    let mut best_rising = 1usize;
    for i in 1..values.len() {
        let step = values[i] - values[i - 1];
        let previous = if i >= 2 { values[i - 1] - values[i - 2] } else { step };
        same_step = if step != 0 && step == previous {
            same_step + 1
        } else {
            2
        };
        rising = if step > 0 { rising + 1 } else { 1 };
        if step.abs() == 1 {
            best_unit = best_unit.max(same_step);
        }
        best_step = best_step.max(same_step);
        best_rising = best_rising.max(rising);
    }
    let multi = atoms.iter().any(|a| a.digits.len() > 1);
    best_unit >= 6
        || (best_unit >= 5 && best_unit == values.len())
        || best_step >= 6
        || (multi && best_rising >= 5 && best_rising == values.len())
}

/// "1234567", "9876543210": the digits themselves count up or down.
fn is_counting(digits: &str) -> bool {
    let bytes = digits.as_bytes();
    let mut up = 1;
    let mut down = 1;
    for pair in bytes.windows(2) {
        up = if (pair[0] - b'0' + 1) % 10 == pair[1] - b'0' {
            up + 1
        } else {
            1
        };
        down = if (pair[1] - b'0' + 1) % 10 == pair[0] - b'0' {
            down + 1
        } else {
            1
        };
        if up >= 7 || down >= 7 {
            return true;
        }
    }
    false
}

/// How sure the run is a phone number, whether it can be one at all, and why.
fn classify(atoms: &[Atom], gaps: &[u8], digits: &str, plus: bool, flags: u8) -> (Level, bool, Vec<&'static str>) {
    let n = digits.len();
    let mut seen = [false; 10];
    for b in digits.bytes() {
        seen[(b - b'0') as usize] = true;
    }
    let distinct = seen.iter().filter(|&&s| s).count();
    if !(7..=15).contains(&n) || distinct < 3 || (atoms.len() == 1 && is_counting(digits)) || is_sequence(atoms) {
        return (0, false, Vec::new());
    }
    let words = atoms.iter().filter(|a| a.word).count();
    let singles = atoms.iter().filter(|a| !a.word && a.digits.len() == 1).count();
    let years = atoms.iter().filter(|a| !a.word && is_year(&a.digits)).count();
    let mut reasons = Vec::new();
    let mut level: Level;
    if words >= 2 {
        let only_big = atoms.iter().all(|a| a.digits.len() >= 2);
        level = if n >= 9 && !only_big { 3 } else { 2 };
        reasons.push(if words == atoms.len() {
            "digits_as_words"
        } else {
            "mixed_digits_and_words"
        });
    } else if words == 1 {
        let Some(base) = plain(atoms, gaps, digits, plus) else {
            return (0, false, Vec::new());
        };
        level = base.max(if (9..=13).contains(&n) { 2 } else { 1 });
        if years >= 2 {
            level = 1;
        }
        reasons.push("mixed_digits_and_words");
    } else if singles >= 5 && singles * 2 >= n {
        if n >= 9 && distinct == n {
            // Each digit once: a puzzle row, not a number.
            return (0, false, Vec::new());
        }
        level = if n >= 10 || plus { 3 } else { 2 };
        if gaps.iter().any(|g| g & COMMA != 0) {
            level -= 1;
        }
        reasons.push("spaced_digits");
    } else {
        let Some(base) = plain(atoms, gaps, digits, plus) else {
            return (0, false, Vec::new());
        };
        level = base;
        if plus {
            reasons.push("international_prefix");
        } else if atoms.len() == 1 {
            reasons.push("bare_digits");
        } else {
            reasons.push("plain_number");
        }
    }
    if flags & (KEYCAP | STYLED) != 0 {
        level = 3;
        reasons.push("emoji_digits");
    }
    if flags & UNICODE_DIGITS != 0 {
        reasons.push("unicode_digits");
    }
    (level, true, reasons)
}

/// The level of a run read as plain digit groups; `None` when the groups are
/// a date, an IP address, a decimal, a number with thousands separators or
/// an ISBN.
fn plain(atoms: &[Atom], gaps: &[u8], digits: &str, plus: bool) -> Option<Level> {
    let n = digits.len();
    let k = atoms.len();
    let len = |i: usize| atoms[i].digits.len();
    let all_gaps = |bits: u8| !gaps.is_empty() && gaps.iter().all(|&g| g == bits);
    let year_at = |i: usize| is_year(&atoms[i].digits);
    // Commas: "702,555,0138" can be a number written to dodge a filter;
    // "1,234,567" and any looser list is not.
    if gaps.iter().any(|g| g & COMMA != 0) {
        let grouped = (1..k).all(|i| len(i) == 3);
        return (all_gaps(COMMA) && !grouped && (10..=12).contains(&n) && !plus).then_some(2);
    }
    // A decimal: "40.7128".
    if k == 2 && gaps[0] == DOT {
        return None;
    }
    // An IP address.
    if k == 4
        && all_gaps(DOT)
        && atoms
            .iter()
            .all(|a| a.digits.parse::<u32>().map_or(false, |v| v <= 255))
    {
        return None;
    }
    // A fraction or a tyre size: "24/7", "205/55".
    if k == 2 && gaps[0] & SLASH != 0 {
        return None;
    }
    // A date, or two years.
    let short_date = gaps.iter().all(|g| g & SLASH != 0) && (0..k).all(|i| len(i) <= 2);
    if k == 3 && short_date {
        return None;
    }
    if k == 3 && ((year_at(0) && len(1) <= 2 && len(2) <= 2) || (year_at(2) && len(0) <= 2 && len(1) <= 2)) {
        return None;
    }
    if k == 2 && year_at(0) && year_at(1) {
        return None;
    }
    // An ISBN.
    if (n == 13 && (digits.starts_with("978") || digits.starts_with("979"))) || (n == 10 && k == 4 && len(3) == 1) {
        return None;
    }
    if plus {
        return Some(if n >= 8 { 3 } else { 0 });
    }
    // Thousands separators: "1.234.567", "12 345 678".
    let thousands = k >= 3 && (1..k).all(|i| len(i) == 3) && len(0) <= 3 && !digits.starts_with('0');
    if thousands && (all_gaps(DOT) || all_gaps(SPACE)) {
        // "600 555 027" may be a Spanish number; "1 234 567" is a quantity.
        return if len(0) == 3 && k == 3 { Some(1) } else { None };
    }
    if atoms.iter().any(|a| a.paren) {
        return Some(if n >= 10 { 3 } else { 2 });
    }
    if k == 1 {
        return Some(if (9..=12).contains(&n) { 1 } else { 0 });
    }
    // Loose single digits in the middle, or only groups of four (a card).
    if (1..k).any(|i| len(i) == 1) || (0..k).all(|i| len(i) == 4) {
        return Some(1);
    }
    let trunk = digits.starts_with('0');
    if k == 2 {
        return Some(if trunk && (9..=11).contains(&n) { 2 } else { 1 });
    }
    if !(9..=13).contains(&n) {
        return Some(1);
    }
    // Pairs only: French numbers start with 0; anything else is a list.
    if (0..k).all(|i| len(i) == 2) && !(trunk && k == 5) {
        return Some(1);
    }
    let written = gaps.iter().any(|g| g & (HYPHEN | DOT | SLASH) != 0);
    let mut level = if written && (10..=12).contains(&n) { 3 } else { 2 };
    if n < 10 && (0..k).any(year_at) {
        level = 1;
    }
    Some(level)
}

/// Every run of number atoms in the message, in order.
pub(crate) fn runs(scan: &Scan) -> Vec<Run> {
    let reader = Reader { scan };
    let mut runs = Vec::new();
    let mut at = 0;
    while at < scan.tokens.len() {
        let (run, next) = reader.run(at);
        runs.extend(run);
        at = next;
    }
    runs
}

/// The run as a phone finding, once the words around it are weighed.
pub(crate) fn candidate(scan: &Scan, run: &Run) -> Option<Candidate> {
    if !run.plausible {
        return None;
    }
    let mut level = run.level;
    let mut reasons = run.reasons.clone();
    match scan.near(run.from, run.to, CONTACT_CUES) {
        Near::Not => level = level.saturating_sub(2),
        Near::Cue => {
            level = (level + 1).min(3);
            reasons.push("invitation_phrase");
        }
        Near::Nothing => {}
    }
    (level > 0).then(|| Candidate {
        label: "phone".to_owned(),
        value: run.value.clone(),
        start: run.start,
        end: run.end,
        level,
        reasons,
        rank: 1,
    })
}
