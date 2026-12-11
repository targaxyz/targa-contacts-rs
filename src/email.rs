//! Email addresses, plain and written to dodge filters: "anna at gmail dot
//! com", "anna(at)gmail(dot)com", "anna @ gmail . com".
//!
//! The scanner looks for something that can stand for "@", then reads a few
//! tokens to the left for the name and a few to the right for the domain.
//! The work per "@" is bounded, so the time is linear in the message.

use crate::rules::What;
use crate::scan::{handle_like, Candidate, Near, Scan, EMAIL_CUES};
use crate::token::Kind;

/// How an "@" or a "." was written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mark {
    /// The symbol, with nothing around it.
    Plain,
    /// The symbol, with spaces around it.
    Spaced,
    /// In brackets, or a word that means nothing else: "(at)", "arroba".
    Strong,
    /// A word that is also an ordinary word: "at", "dot".
    Weak,
}

const OPEN: &str = "([{<";

fn closes(open: char) -> char {
    match open {
        '(' => ')',
        '[' => ']',
        '{' => '}',
        _ => '>',
    }
}

struct Reader<'s, 'a> {
    scan: &'s Scan<'a>,
}

impl Reader<'_, '_> {
    /// A mark for `symbol` ('@' or '.') at token `at`: how it was written and
    /// how many tokens it covers.
    fn mark(&self, at: usize, symbol: char) -> Option<(Mark, usize)> {
        let scan = self.scan;
        let tokens = &scan.tokens;
        let token = tokens.get(at)?;
        let word = |at: usize| {
            scan.rules.find(tokens, at, |w| match (w, symbol) {
                (What::At { strong }, '@') | (What::Dot { strong }, '.') => Some(*strong),
                _ => None,
            })
        };
        if token.is(symbol) {
            let tight = at > 0 && !token.space && scan.glued(at + 1);
            return Some((if tight { Mark::Plain } else { Mark::Spaced }, 1));
        }
        if token.is_any(OPEN) {
            let close = closes(token.text.chars().next()?);
            let inner = if tokens.get(at + 1).is_some_and(|t| t.is(symbol)) {
                1
            } else {
                word(at + 1)?.1
            };
            return tokens
                .get(at + 1 + inner)
                .filter(|t| t.is(close))
                .map(|_| (Mark::Strong, inner + 2));
        }
        if !matches!(token.kind, Kind::Word | Kind::Han) {
            return None;
        }
        word(at).map(|(strong, len)| (if strong { Mark::Strong } else { Mark::Weak }, len))
    }

    /// A mark that ends just before token `end`, looking at most four
    /// tokens back: the dot or symbol word inside a spelled-out name.
    fn mark_before(&self, end: usize) -> Option<(char, usize)> {
        let tokens = &self.scan.tokens;
        for len in 1..=4.min(end) {
            let at = end - len;
            if let Some((mark, found)) = self.mark(at, '.') {
                // "sorry. nora" is the end of a sentence, not a spelled dot.
                let stop = tokens[at].is('.') && !tokens[at].space;
                if found == len && mark != Mark::Plain && !stop {
                    return Some(('.', at));
                }
            }
            let symbol = self.scan.rules.find(tokens, at, |w| match w {
                What::Symbol(c) => Some(*c),
                _ => None,
            });
            if let Some((c, found)) = symbol {
                if found == len {
                    return Some((c, at));
                }
            }
        }
        None
    }

    /// A piece of a name that ends just before token `end`: letters, digits
    /// and `._+-` with nothing between them. Gives its first token.
    fn piece_before(&self, end: usize) -> Option<usize> {
        let tokens = &self.scan.tokens;
        let mut from = end;
        let mut first_good = None;
        while from > 0 && end - from < 24 {
            let token = &tokens[from - 1];
            if from < end && tokens[from].space {
                break;
            }
            let part = &self.scan.text[token.start..token.end];
            match token.kind {
                Kind::Word | Kind::Digits if part.is_ascii() => first_good = Some(from - 1),
                Kind::Punct if token.is_any("._+-") && from < end => {}
                _ => break,
            }
            from -= 1;
        }
        first_good
    }

    /// True for a token that is one ASCII letter or digit.
    fn single(&self, at: usize) -> bool {
        self.scan
            .tokens
            .get(at)
            .is_some_and(|t| matches!(t.kind, Kind::Word | Kind::Digits) && t.end - t.start == 1 && t.text.is_ascii())
    }

    /// Letters spaced out one by one that end just before token `end`:
    /// "h a n n a h". Gives the first token when there are three or more.
    fn letters_before(&self, end: usize) -> Option<usize> {
        let tokens = &self.scan.tokens;
        let mut from = end;
        while from > 0 && end - from < 40 && self.single(from - 1) && (from == end || tokens[from].space) {
            from -= 1;
        }
        (end - from >= 3).then_some(from)
    }

    /// Letters spaced out one by one from token `at` on, as one word, with
    /// the token after them.
    fn letters_from(&self, at: usize) -> Option<(String, usize)> {
        let tokens = &self.scan.tokens;
        let mut to = at;
        let mut word = String::new();
        while to - at < 40 && self.single(to) && (to == at || tokens[to].space) {
            word.push_str(&tokens[to].text);
            to += 1;
        }
        (to - at >= 2).then_some((word, to))
    }

    /// The name before the mark at token `at`: its text, its first token and
    /// whether its letters were spaced out.
    fn local(&self, at: usize, mark: Mark) -> Option<(String, usize, bool)> {
        let scan = self.scan;
        let tokens = &scan.tokens;
        if at == 0 || (mark == Mark::Plain && tokens[at].space) {
            return None;
        }
        if mark != Mark::Plain {
            if let Some(from) = self.letters_before(at) {
                let local: String = tokens[from..at].iter().map(|t| t.text.as_str()).collect();
                return Some((local, from, true));
            }
        }
        let mut from = self.piece_before(at)?;
        let mut local = scan.text[tokens[from].start..tokens[at - 1].end].to_ascii_lowercase();
        // "tom dot baker", "ana guion bajo 92".
        for _ in 0..3 {
            let Some((symbol, mark_at)) = self.mark_before(from) else {
                break;
            };
            let Some(piece) = self.piece_before(mark_at) else { break };
            let part = scan.text[tokens[piece].start..tokens[mark_at - 1].end].to_ascii_lowercase();
            local = format!("{part}{symbol}{local}");
            from = piece;
        }
        // "I'm at risk": the "m" is the end of another word.
        let cut = from > 0 && !tokens[from].space && tokens[from - 1].is_any("'\u{2019}");
        (local.len() <= 64 && !cut).then_some((local, from, false))
    }

    /// The domain after token `at`: labels, how each dot was written, and the
    /// token after each label.
    fn domain(&self, mut at: usize, first_tight: bool) -> Vec<(String, Mark, usize)> {
        let scan = self.scan;
        let tokens = &scan.tokens;
        let mut labels: Vec<(String, Mark, usize)> = Vec::new();
        let mut mark = Mark::Plain;
        let mut tight = first_tight;
        while labels.len() < 5 {
            let from = at;
            if !tight {
                if let Some((label, to)) = self.letters_from(at) {
                    labels.push((label, mark, to));
                    at = to;
                    let Some((next, len)) = self.mark(at, '.') else { break };
                    mark = next;
                    tight = next == Mark::Plain;
                    at += len;
                    continue;
                }
            }
            while let Some(token) = tokens.get(at) {
                let inside = at > from;
                if (token.space && (inside || tight)) || at - from >= 12 {
                    break;
                }
                let part = &scan.text[token.start..token.end];
                let good = match token.kind {
                    Kind::Word | Kind::Digits => part.is_ascii(),
                    _ => inside && token.is('-'),
                };
                if !good {
                    break;
                }
                at += 1;
            }
            // A label does not end with a hyphen.
            while at > from && tokens[at - 1].is('-') {
                at -= 1;
            }
            if at == from {
                break;
            }
            let label = scan.text[tokens[from].start..tokens[at - 1].end].to_ascii_lowercase();
            labels.push((label, mark, at));
            let Some((next, len)) = self.mark(at, '.') else { break };
            mark = next;
            tight = next == Mark::Plain;
            at += len;
        }
        labels
    }

    /// The email around the "@" mark at token `at`, when there is one.
    fn email(&self, at: usize) -> Option<Candidate> {
        let scan = self.scan;
        let rules = scan.rules;
        let tokens = &scan.tokens;
        let (at_mark, at_len) = self.mark(at, '@')?;
        let (local, from, spaced_letters) = self.local(at, at_mark)?;
        let labels = self.domain(at + at_len, at_mark == Mark::Plain);
        // "look up @quiet.harbor": an @ glued to what follows starts a
        // handle, unless a mail provider follows.
        let tag = tokens[at].is('@') && tokens[at].space && scan.glued(at + 1);
        if tag
            && !labels
                .first()
                .is_some_and(|(label, _, _)| rules.providers.contains(label))
        {
            return None;
        }
        // The longest domain that ends in a top-level domain.
        let weak_at = at_mark == Mark::Weak;
        let mut cut = None;
        let mut all_plain = true;
        for (i, (label, mark, _)) in labels.iter().enumerate().skip(1) {
            all_plain &= *mark == Mark::Plain;
            let letters = label.len() >= 2 && label.bytes().all(|b| b.is_ascii_alphabetic());
            let provider = rules.providers.contains(&labels[0].0);
            let known = if !all_plain {
                rules.spoken_tlds.contains(label) || (provider && rules.tlds.contains(label))
            } else if at_mark == Mark::Plain {
                letters
            } else {
                // "see you @ work.it": only a real ending counts.
                rules.tlds.contains(label)
            };
            if known {
                cut = Some((i, all_plain));
            }
        }
        let (last, plain_dots) = cut?;
        let domain: Vec<&str> = labels[..=last].iter().map(|(label, _, _)| label.as_str()).collect();
        let to = labels[last].2;
        let marks = || std::iter::once(at_mark).chain(labels[1..=last].iter().map(|(_, mark, _)| *mark));
        let mut reasons = Vec::new();
        let level = if weak_at {
            let stop = from + 1 == at && rules.is(tokens, from, &What::StopLocal).is_some();
            if stop || local.len() < 2 || !local.bytes().any(|b| b.is_ascii_alphabetic()) {
                return None;
            }
            reasons.push("spelled_out_email");
            let cue = scan.near(from, to, EMAIL_CUES) == Near::Cue;
            if cue {
                reasons.push("invitation_phrase");
            }
            if rules.providers.contains(domain[0]) || cue {
                3
            } else if handle_like(&local) {
                2
            } else {
                1
            }
        } else if at_mark == Mark::Plain && plain_dots {
            reasons.push("plain_email");
            3
        } else {
            if marks().any(|m| matches!(m, Mark::Strong | Mark::Weak)) {
                reasons.push("spelled_out_email");
            }
            if marks().any(|m| m == Mark::Spaced) {
                reasons.push("spaced_email");
            }
            3
        };
        if spaced_letters {
            reasons.push("spaced_letters");
        }
        Some(Candidate {
            label: "email".to_owned(),
            value: format!("{local}@{}", domain.join(".")),
            start: tokens[from].start,
            end: tokens[to - 1].end,
            level,
            reasons,
            rank: 2,
        })
    }
}

/// Every email in the message.
pub(crate) fn candidates(scan: &Scan) -> Vec<Candidate> {
    let reader = Reader { scan };
    (0..scan.tokens.len()).filter_map(|at| reader.email(at)).collect()
}
