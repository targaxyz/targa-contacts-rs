//! What the scanners share: the tokens of one message with the cue words
//! marked, and the candidate findings they hand back.

use crate::rules::{Rules, What, CUE_CONTACT, CUE_EMAIL, CUE_PHONE, NOT_BEFORE};
use crate::token::{self, Kind, Token};

/// Confidence as a number: 1 low, 2 medium, 3 high; 0 is not reported.
pub(crate) type Level = u8;

/// A finding before the options are applied and overlaps are settled.
#[derive(Debug, Clone)]
pub(crate) struct Candidate {
    pub(crate) label: String,
    pub(crate) value: String,
    /// Byte range in the original text.
    pub(crate) start: usize,
    pub(crate) end: usize,
    pub(crate) level: Level,
    /// Reason codes, in the order found.
    pub(crate) reasons: Vec<&'static str>,
    /// Which finding wins when two overlap: higher first.
    pub(crate) rank: u8,
}

/// One message, split into tokens, with what the rule files say about them.
pub(crate) struct Scan<'a> {
    pub(crate) text: &'a str,
    pub(crate) tokens: Vec<Token>,
    pub(crate) rules: &'static Rules,
    /// For each token, the cues that start there.
    cue_start: Vec<u8>,
    /// For each token, the cues that end there.
    cue_end: Vec<u8>,
}

/// What stands around a span.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Near {
    Nothing,
    /// A phrase that asks for contact.
    Cue,
    /// A word that says the number is something else.
    Not,
}

impl<'a> Scan<'a> {
    pub(crate) fn new(text: &'a str, rules: &'static Rules) -> Self {
        let tokens = token::tokenize(text);
        let mut cue_start = vec![0u8; tokens.len()];
        let mut cue_end = vec![0u8; tokens.len()];
        for at in 0..tokens.len() {
            rules.each(&tokens, at, |what, len| {
                if let What::Cue(bits) = what {
                    cue_start[at] |= bits;
                    cue_end[at + len - 1] |= bits;
                }
            });
        }
        Scan {
            text,
            tokens,
            rules,
            cue_start,
            cue_end,
        }
    }

    /// True when the token at `at` exists and has no white space before it.
    pub(crate) fn glued(&self, at: usize) -> bool {
        self.tokens.get(at).is_some_and(|t| !t.space)
    }

    /// The cues that start at token `at`.
    pub(crate) fn starts(&self, at: usize) -> u8 {
        self.cue_start.get(at).copied().unwrap_or(0)
    }

    /// Looks up to three tokens before `from` and after `to` for a cue from
    /// `mask`, without crossing the end of a sentence or a line. A word that
    /// says "not a phone number" just before wins over a cue further away.
    pub(crate) fn near(&self, from: usize, to: usize, mask: u8) -> Near {
        let stop = |t: &Token| t.is_any(".!?。;");
        // A word that says "not a phone number" wins wherever it stands in
        // the window; otherwise any cue counts.
        let mut cue = false;
        let mut at = from;
        for _ in 0..4 {
            if at == 0 || self.tokens[at].newline {
                break;
            }
            at -= 1;
            if stop(&self.tokens[at]) {
                break;
            }
            if mask & CUE_PHONE != 0 && self.cue_end[at] & NOT_BEFORE != 0 {
                return Near::Not;
            }
            cue |= self.cue_end[at] & mask != 0;
        }
        if cue {
            return Near::Cue;
        }
        for at in to..(to + 4).min(self.tokens.len()) {
            let token = &self.tokens[at];
            if token.newline || stop(token) {
                break;
            }
            if self.cue_start[at] & mask != 0 {
                return Near::Cue;
            }
        }
        Near::Nothing
    }

    /// The original text of tokens `from..to`, without the characters that
    /// take no room (zero-width characters and the like).
    pub(crate) fn written(&self, from: usize, to: usize) -> String {
        let slice = &self.text[self.tokens[from].start..self.tokens[to - 1].end];
        slice.chars().filter(|&c| !token::is_ignored(c)).collect()
    }

    /// A run of handle characters that starts at token `at`, with nothing
    /// between its tokens: letters, digits, `_`, `.` and `-`, all ASCII, at
    /// most 32 characters, ending on a letter, digit or `_`. Gives the handle
    /// as written and the token after it.
    pub(crate) fn handle(&self, at: usize) -> Option<(String, usize)> {
        self.tokens.get(at)?;
        let mut end = at;
        let mut last_good = None;
        while let Some(token) = self.tokens.get(end) {
            if (end > at && token.space) || end - at >= 40 {
                break;
            }
            let good = match token.kind {
                // "＿" reads as "_" for matching but is not part of a handle.
                _ if !token.ascii => false,
                Kind::Word | Kind::Digits => true,
                Kind::Punct if token.is('_') => true,
                Kind::Punct => {
                    if !token.is_any(".-") || end == at {
                        break;
                    }
                    end += 1;
                    continue;
                }
                Kind::Han => false,
            };
            if !good {
                break;
            }
            end += 1;
            last_good = Some(end);
        }
        let end = last_good?;
        let handle = self.written(at, end);
        (handle.len() <= 32).then_some((handle, end))
    }
}

/// True when a handle is more than a plain word: it has a digit, an
/// underscore or a dot next to its letters.
pub(crate) fn handle_like(handle: &str) -> bool {
    let letters = handle.bytes().any(|b| b.is_ascii_alphabetic());
    letters && handle.bytes().any(|b| b.is_ascii_digit() || b == b'_' || b == b'.')
}

/// The cue kinds that lift a phone number or a handle.
pub(crate) const CONTACT_CUES: u8 = CUE_PHONE | CUE_CONTACT;
/// The cue kind that lifts an email.
pub(crate) const EMAIL_CUES: u8 = CUE_EMAIL;
