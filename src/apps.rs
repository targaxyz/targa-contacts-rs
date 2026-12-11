//! Messenger apps: a name next to a handle or number, an invitation phrase
//! around a name, the apps' own links, and @handles with no app named.

use std::collections::HashMap;

use crate::phone::Run;
use crate::rules::{Class, What, CUE_CONTACT};
use crate::scan::{handle_like, Candidate, Level, Near, Scan};
use crate::token::Kind;

/// What stands with an app name.
struct Value<'a> {
    text: String,
    /// Reason codes carried over from a phone number.
    reasons: &'a [&'static str],
    /// Token range.
    from: usize,
    to: usize,
    kind: ValueKind,
    /// A phone number that stands well on its own: ten digits or more, or
    /// written in a phone format.
    solid: bool,
    /// A comma or the end of a sentence stood between the name and it.
    far: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ValueKind {
    Phone,
    /// Written with "@".
    AtHandle,
    /// Has digits, "_" or "." among its letters.
    Handle,
    /// A plain word; a handle only by its place in the sentence.
    Word,
}

struct Reader<'s, 'a> {
    scan: &'s Scan<'a>,
    runs: &'s [Run],
    run_from: HashMap<usize, usize>,
    run_to: HashMap<usize, usize>,
}

impl<'s, 'a> Reader<'s, 'a> {
    fn phone(&self, index: Option<&usize>) -> Option<Value<'s>> {
        let run = &self.runs[*index?];
        run.plausible.then(|| Value {
            text: run.value.clone(),
            reasons: &run.reasons,
            from: run.from,
            to: run.to,
            kind: ValueKind::Phone,
            solid: run.level >= 2 || run.value.len() >= 10,
            far: false,
        })
    }

    /// The handle or number after an app name, starting at token `at`:
    /// "is @name", ": name_92", "id: name", "+1 912 555 0100". `invited` says
    /// an invitation phrase came before, which lets a plain last word count.
    fn after(&self, mut at: usize, invited: bool, name_end: usize) -> Option<Value<'s>> {
        let scan = self.scan;
        let (tokens, rules) = (&scan.tokens, scan.rules);
        let start = at;
        let mut marked = false;
        let mut tagged = false;
        // A "?" or "!" was passed: what follows is another sentence.
        let mut crossed = false;
        let mut far = false;
        while at - start < 5 {
            let token = tokens.get(at)?;
            if token.newline {
                return None;
            }
            if self.run_from.contains_key(&at) {
                break;
            }
            if let Some(len) = rules.is(tokens, at, &What::HandleWord) {
                at += len;
            } else if let Some(len) = rules.is(tokens, at, &What::Copula) {
                marked = true;
                at += len;
            } else if token.is_any(",(?!") {
                crossed |= token.is_any("?!");
                far |= token.is_any(",?!");
                at += 1;
            } else if token.is('@') && scan.glued(at + 1) {
                tagged = true;
                at += 1;
                break;
            } else {
                break;
            }
        }
        if let Some(value) = self.phone(self.run_from.get(&at)) {
            return Some(Value { far, ..value });
        }
        // "wx123": one word, not a name and a handle.
        if at == name_end && scan.glued(at) && at > 0 && tokens[at - 1].kind == Kind::Word {
            return None;
        }
        let (handle, to) = scan.handle(at)?;
        if handle.len() < 2 || !handle.bytes().any(|b| b.is_ascii_alphabetic()) {
            return None;
        }
        let kind = if tagged {
            ValueKind::AtHandle
        } else if handle_like(&handle) {
            ValueKind::Handle
        } else {
            // A plain word. It is a handle when it was introduced ("is",
            // ":") or follows an invitation, is not a word the rule files
            // know, and the sentence does not simply go on after it.
            let known = (at..to).any(|i| rules.knows(&tokens[i]));
            let goes_on = tokens.get(to).is_some_and(|t| {
                let word = matches!(t.kind, Kind::Word | Kind::Han) && scan.starts(to) == 0;
                !t.newline && (word || (t.is_any("'\u{2019}") && !t.space))
            });
            if handle.len() < 3 || known || goes_on || !(marked || (invited && !crossed)) {
                return None;
            }
            ValueKind::Word
        };
        Some(Value {
            text: handle,
            reasons: &[],
            from: at,
            to,
            kind,
            solid: true,
            far,
        })
    }

    /// The number or @handle before an app name that starts at token `at`:
    /// "912 555 0100 is my whatsapp", "@anna_92_demo on telegram". Gives the value
    /// and whether joining words stood between.
    fn before(&self, mut at: usize) -> Option<(Value<'s>, bool)> {
        let scan = self.scan;
        let (tokens, rules) = (&scan.tokens, scan.rules);
        let start = at;
        while at > 0 && start - at < 3 {
            let token = &tokens[at - 1];
            let joiner = token.is_any("(-:,") || rules.is(tokens, at - 1, &What::Joiner) == Some(1);
            if !joiner || tokens[at].newline {
                break;
            }
            at -= 1;
        }
        let joined = at < start;
        if let Some(value) = self.phone(self.run_to.get(&at)) {
            return Some((value, joined));
        }
        // Walk back over a handle to its "@", or to its start when joining
        // words stand between: "anna_k_demo on telegram".
        let mut from = at;
        while from > 0 && at - from < 40 {
            let token = &tokens[from - 1];
            if from < at && tokens[from].space {
                return None;
            }
            if token.is('@') {
                let (handle, to) = scan.handle(from)?;
                let free = from < 2 || tokens[from - 1].space || tokens[from - 2].kind == Kind::Punct;
                return (to == at && free).then(|| {
                    let text = handle;
                    (
                        Value {
                            text,
                            reasons: &[],
                            from: from - 1,
                            to,
                            kind: ValueKind::AtHandle,
                            solid: true,
                            far: false,
                        },
                        joined,
                    )
                });
            }
            let part = matches!(token.kind, Kind::Word | Kind::Digits) || token.is_any("_.-");
            if !part || token.space || from == 1 {
                // The start of a word: a handle when it looks like one.
                let first = if part { from - 1 } else { from };
                let (handle, to) = scan.handle(first)?;
                let free = first == 0 || tokens[first].space;
                return (to == at && free && joined && first < at && handle.contains('_')).then(|| {
                    let text = handle;
                    (
                        Value {
                            text,
                            reasons: &[],
                            from: first,
                            to,
                            kind: ValueKind::Handle,
                            solid: true,
                            far: false,
                        },
                        joined,
                    )
                });
            }
            from -= 1;
        }
        None
    }

    /// The finding for the app name at tokens `at..end`, when there is one.
    fn named(&self, at: usize, end: usize, app: usize, class: Class, verb: bool) -> Option<Candidate> {
        let scan = self.scan;
        let tokens = &scan.tokens;
        // Part of a link, a handle or a host name: not a name in a sentence.
        if at > 0 && scan.glued(at) && tokens[at - 1].is_any("@./\\_-") {
            return None;
        }
        if scan.glued(end) && tokens[end].is_any("./_") && scan.glued(end + 1) {
            return None;
        }
        let mut invitation = scan.rules.invitation(tokens, at, end, verb);
        let (mut from, mut to) = invitation.map_or((at, end), |i| (i.from, i.to));
        let soft = invitation.is_some_and(|i| i.soft);
        // Only a plain request ("add me on ...", "kik me") lets a plain last
        // word be the handle, and not across a question mark.
        let direct = invitation.is_some_and(|i| !i.soft || i.verb);
        let invited = direct && !tokens[to - 1].is_any("?!");
        let mut joined = false;
        let mut value = self.after(to, invited, end);
        // "anna_k_demo on telegram, 912 555 0100 (whatsapp)": what stands right
        // before the name is closer than what follows a comma.
        if value.as_ref().map_or(true, |v| v.far) {
            if let Some((found, with_words)) = self.before(from) {
                // "2025550123 line": a common word needs joining words.
                if with_words || (value.is_none() && (class != Class::CommonWord || invited)) {
                    joined = true;
                    value = Some(found);
                }
            }
        }
        if value.is_none() && (invitation.is_some() || class == Class::Name) {
            // "better on signal, more private, my number +34 757 555 090".
            value = self.nearby(to);
            joined |= value.is_some();
        }
        let common = class == Class::CommonWord;
        let after_all = value.as_ref().map_or(to, |v| v.to.max(to));
        if soft && self.goes_on(after_all) && value.as_ref().map_or(true, |v| v.kind == ValueKind::Word) {
            // "do you have whatsapp installed", "telegram me gusta": the
            // words after make it another sentence.
            invitation = None;
            (from, to) = (at, end);
            if value.as_ref().is_some_and(|v| v.kind == ValueKind::Word) {
                value = None;
            }
        }
        let invited = invitation.is_some();
        // "Seattle WA 98101-1234": a short code and a weak number say little.
        let loose = !invited && !joined && !self.marked(end);
        if class != Class::Name && loose && value.as_ref().is_some_and(|v| !v.solid) {
            return None;
        }
        let level: Level = match value.as_ref().map(|v| v.kind) {
            None if invited => 2,
            None => return None,
            // "hit my line 912 555 0100": the word is not the app.
            Some(ValueKind::Phone) if common && !invited && !joined && !self.marked(end) => return None,
            Some(ValueKind::Phone | ValueKind::AtHandle) => 3,
            Some(ValueKind::Handle) if common && !invited && !self.marked(end) => 2,
            Some(ValueKind::Handle) => 3,
            Some(ValueKind::Word) => 2,
        };
        let mut reasons = vec!["app_named"];
        if invited {
            reasons.push("invitation_phrase");
        }
        let mut text = String::new();
        if let Some(value) = value {
            from = from.min(value.from);
            to = to.max(value.to);
            reasons.extend(
                value
                    .reasons
                    .iter()
                    .filter(|r| !["bare_digits", "plain_number"].contains(r)),
            );
            text = value.text;
        }
        Some(Candidate {
            label: scan.rules.labels[app].clone(),
            value: text,
            start: tokens[from].start,
            end: tokens[to - 1].end,
            level,
            reasons,
            rank: 3,
        })
    }

    /// A number, an @handle or "id: name" within ten tokens after an app
    /// name, on the same line and before any other app name.
    fn nearby(&self, to: usize) -> Option<Value<'s>> {
        let scan = self.scan;
        let (tokens, rules) = (&scan.tokens, scan.rules);
        for at in to..(to + 10).min(tokens.len()) {
            let token = &tokens[at];
            if token.newline
                || rules
                    .find(tokens, at, |w| matches!(w, What::Alias { .. }).then_some(()))
                    .is_some()
            {
                return None;
            }
            if let Some(value) = self.phone(self.run_from.get(&at)).filter(|v| v.solid) {
                return Some(Value { far: true, ..value });
            }
            let free = at == 0 || token.space || tokens[at - 1].kind == Kind::Punct;
            if token.is('@') && free && scan.glued(at + 1) {
                let (handle, end) = scan.handle(at + 1)?;
                let text = handle;
                return Some(Value {
                    text,
                    reasons: &[],
                    from: at,
                    to: end,
                    kind: ValueKind::AtHandle,
                    solid: true,
                    far: true,
                });
            }
            if let Some(len) = rules.is(tokens, at, &What::HandleWord) {
                // Only "id: name" and "id = name"; "the app is dead" has no handle.
                if tokens.get(at + len).is_some_and(|t| t.is_any(":=")) {
                    let copula = 1;
                    let (handle, end) = scan.handle(at + len + copula)?;
                    let text = handle;
                    let kind = ValueKind::Handle;
                    return (text.len() >= 3).then_some(Value {
                        text,
                        reasons: &[],
                        from: at,
                        to: end,
                        kind,
                        solid: true,
                        far: true,
                    });
                }
            }
        }
        None
    }

    /// True when the sentence goes on after token `to` with a word that is
    /// not one of the closers ("please", "too").
    fn goes_on(&self, to: usize) -> bool {
        let (tokens, rules) = (&self.scan.tokens, self.scan.rules);
        tokens.get(to).is_some_and(|t| {
            !t.newline && matches!(t.kind, Kind::Word | Kind::Han) && rules.is(tokens, to, &What::Closer).is_none()
        })
    }

    /// True when the token after an app name introduces a value: "is", ":",
    /// "id", "@".
    fn marked(&self, at: usize) -> bool {
        let (tokens, rules) = (&self.scan.tokens, self.scan.rules);
        rules.is(tokens, at, &What::Copula).is_some()
            || rules.is(tokens, at, &What::HandleWord).is_some()
            || tokens.get(at).is_some_and(|t| t.is('@'))
    }

    /// The finding for an app link whose fixed part is tokens `at..end`.
    fn link(&self, at: usize, end: usize, app: usize, param: Option<&str>, ignore: &[String]) -> Option<Candidate> {
        let scan = self.scan;
        let tokens = &scan.tokens;
        // "https://", "www." and nothing else may stand right before.
        let mut from = at;
        if from >= 2 && scan.glued(from) && tokens[from - 1].is('.') && !tokens[from - 1].space {
            if tokens[from - 2].text != "www" {
                return None;
            }
            from -= 2;
        }
        if from > 0 && scan.glued(from) {
            let scheme = from >= 4
                && (1..=3).all(|i| !tokens[from - i + 1].space)
                && tokens[from - 1].is('/')
                && tokens[from - 2].is('/')
                && tokens[from - 3].is(':')
                && matches!(tokens[from - 4].text.as_str(), "http" | "https");
            if scheme {
                from -= 4;
            } else if matches!(tokens[from - 1].kind, Kind::Word | Kind::Digits) || tokens[from - 1].is_any("@.-_") {
                return None;
            }
        }
        let mut value_at = end;
        if let Some(param) = param {
            // "...?phone=123": find the parameter within the link.
            let mut found = None;
            let mut i = end;
            while scan.glued(i) && i - end < 60 {
                if tokens[i].text == param && scan.glued(i + 1) && tokens[i + 1].is('=') {
                    found = Some(i + 2);
                    break;
                }
                i += 1;
            }
            value_at = found?;
        }
        if !scan.glued(value_at) {
            return None;
        }
        while scan.glued(value_at) && tokens[value_at].is_any("~@") {
            value_at += 1;
        }
        let plus = scan.glued(value_at) && tokens[value_at].is('+');
        let (handle, to) = scan
            .handle(value_at + usize::from(plus))
            .filter(|_| scan.glued(value_at + usize::from(plus)))?;
        if ignore.iter().any(|word| word.eq_ignore_ascii_case(&handle)) {
            return None;
        }
        Some(Candidate {
            label: scan.rules.labels[app].clone(),
            value: format!("{}{handle}", if plus { "+" } else { "" }),
            start: tokens[from].start,
            end: tokens[to - 1].end,
            level: 3,
            reasons: vec!["app_link"],
            rank: 4,
        })
    }

    /// The finding for an "@" at token `at` that starts a handle.
    fn handle(&self, at: usize) -> Option<Candidate> {
        let scan = self.scan;
        let tokens = &scan.tokens;
        if !tokens[at].is('@') || !scan.glued(at + 1) {
            return None;
        }
        // "sampleuser@gmail.com" is an email, not a handle.
        if at > 0 && scan.glued(at) && matches!(tokens[at - 1].kind, Kind::Word | Kind::Digits) {
            return None;
        }
        let (handle, to) = scan.handle(at + 1)?;
        if handle.len() < 2 || !handle.bytes().any(|b| b.is_ascii_alphabetic()) {
            return None;
        }
        let mut reasons = vec!["at_handle"];
        let mut level = 1;
        if scan.near(at, to, CUE_CONTACT) == Near::Cue {
            reasons.push("invitation_phrase");
            level = 2;
        }
        Some(Candidate {
            label: "handle".to_owned(),
            value: handle,
            start: tokens[at].start,
            end: tokens[to - 1].end,
            level,
            reasons,
            rank: 0,
        })
    }
}

/// Every app finding and every @handle in the message. `runs` are the number
/// runs already read, so a number next to an app name is taken from there.
pub(crate) fn candidates(scan: &Scan, runs: &[Run], messengers: bool, handles: bool) -> Vec<Candidate> {
    let reader = Reader {
        scan,
        runs,
        run_from: runs.iter().enumerate().map(|(i, run)| (run.from, i)).collect(),
        run_to: runs.iter().enumerate().map(|(i, run)| (run.to, i)).collect(),
    };
    let mut found = Vec::new();
    for at in 0..scan.tokens.len() {
        if handles {
            found.extend(reader.handle(at));
        }
        if !messengers {
            continue;
        }
        scan.rules.each(&scan.tokens, at, |what, len| {
            let candidate = match what {
                What::Alias { app, class, verb } => reader.named(at, at + len, *app, *class, *verb),
                What::Link { app, param, ignore } => reader.link(at, at + len, *app, param.as_deref(), ignore),
                _ => None,
            };
            found.extend(candidate);
        });
    }
    found
}
