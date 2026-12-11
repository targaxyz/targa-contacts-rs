//! The rules read from the files under `data/`: app names and links, number
//! words, "at" and "dot" words, invitation phrases and the words that tell a
//! phone number from an order number.
//!
//! Every phrase is stored as the tokens it is made of, keyed by its first
//! token, so looking up what starts at a position in a message is one hash
//! lookup and a few short comparisons.

use std::collections::{HashMap, HashSet};

use crate::json::{self, Json};
use crate::token::{self, Token};

/// A phrase asking to call or text stands near.
pub(crate) const CUE_PHONE: u8 = 1;
/// A word for email stands near.
pub(crate) const CUE_EMAIL: u8 = 2;
/// A phrase asking to add, find or follow stands near.
pub(crate) const CUE_CONTACT: u8 = 4;
/// A word such as "order" that makes the number after it not a phone number.
pub(crate) const NOT_BEFORE: u8 = 8;
/// A unit such as "km" that makes the number before it not a phone number.
pub(crate) const NOT_AFTER: u8 = 16;

/// How sure a name is to mean the app.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Class {
    /// The app's own name: "whatsapp".
    Name,
    /// A short code: "wa", "tg".
    Abbreviation,
    /// A name that is also an ordinary word: "line", "signal".
    CommonWord,
}

/// What a phrase means.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum What {
    Digit {
        digits: String,
        weak: bool,
    },
    Tens(char),
    Hundreds(char),
    HundredWord,
    Multiplier(u8),
    Connector,
    Plus,
    At {
        strong: bool,
    },
    Dot {
        strong: bool,
    },
    Symbol(char),
    Cue(u8),
    Alias {
        app: usize,
        class: Class,
        verb: bool,
    },
    HandleWord,
    Copula,
    Joiner,
    NotHandle,
    StopLocal,
    Closer,
    Link {
        app: usize,
        param: Option<String>,
        ignore: Vec<String>,
    },
}

#[derive(Debug)]
struct Entry {
    /// The tokens after the first one.
    rest: Vec<String>,
    what: What,
}

#[derive(Debug)]
struct Template {
    before: Vec<String>,
    after: Vec<String>,
    /// The slot is `{verb}`: only names usable as a verb fit.
    verb: bool,
    /// Counts only at the end of a clause: "do you have {app}".
    soft: bool,
}

/// An invitation phrase found around an app name.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Invitation {
    /// Token range of the whole phrase.
    pub(crate) from: usize,
    pub(crate) to: usize,
    /// Counts only at the end of a clause.
    pub(crate) soft: bool,
    /// The app name is the verb: "kik me".
    pub(crate) verb: bool,
}

/// All rules, ready for matching.
#[derive(Debug, Default)]
pub(crate) struct Rules {
    /// The label of each app, in file order.
    pub(crate) labels: Vec<String>,
    phrases: HashMap<String, Vec<Entry>>,
    templates: Vec<Template>,
    /// Templates by the token just before the slot.
    by_before: HashMap<String, Vec<usize>>,
    /// Templates that start with the slot, by the token just after it.
    by_after: HashMap<String, Vec<usize>>,
    /// Top-level domains accepted after a written dot.
    pub(crate) tlds: HashSet<String>,
    /// Top-level domains accepted after a spoken or spaced dot.
    pub(crate) spoken_tlds: HashSet<String>,
    /// First labels of well-known mail providers: "gmail".
    pub(crate) providers: HashSet<String>,
}

const LANGUAGE_KEYS: [&str; 29] = [
    "version",
    "language",
    "digits",
    "weak_digits",
    "tens",
    "hundreds",
    "hundred_words",
    "multipliers",
    "connectors",
    "plus",
    "at_strong",
    "at_weak",
    "dot_strong",
    "dot_weak",
    "symbols",
    "stop_locals",
    "phone_cues",
    "email_cues",
    "contact_cues",
    "not_phone_before",
    "not_phone_after",
    "invitations",
    "soft_invitations",
    "closers",
    "handle_words",
    "copulas",
    "joiners",
    "not_handles",
    "comment",
];

fn digits_only(text: &str, max: usize) -> bool {
    !text.is_empty() && text.len() <= max && text.bytes().all(|b| b.is_ascii_digit())
}

fn one_digit(text: &str) -> Option<char> {
    let mut chars = text.chars();
    match (chars.next(), chars.next()) {
        (Some(c), None) if c.is_ascii_digit() => Some(c),
        _ => None,
    }
}

impl Rules {
    /// Builds the rules from the embedded files: `(name, contents)` pairs with
    /// names relative to `data/`.
    pub(crate) fn load(files: &[(&str, &str)]) -> Result<Rules, String> {
        let mut rules = Rules::default();
        // Apps first: the other files refer to nothing in them, but labels
        // should keep the order of apps.json whatever the file order is.
        for &(name, text) in files {
            let doc = json::parse(text).map_err(|e| format!("data/{name}: {e}"))?;
            if doc.get("version") != Some(&Json::Num(1.0)) {
                return Err(format!("data/{name}: \"version\" must be 1"));
            }
            let result = if name == "apps.json" {
                rules.load_apps(&doc)
            } else if name == "email.json" {
                rules.load_email(&doc)
            } else if name.starts_with("languages/") {
                rules.load_language(&doc)
            } else {
                Err("not a known rule file (apps.json, email.json, languages/*.json)".to_owned())
            };
            result.map_err(|e| format!("data/{name}: {e}"))?;
        }
        if rules.labels.is_empty() {
            return Err("data/apps.json is missing or names no app".to_owned());
        }
        for entries in rules.phrases.values_mut() {
            // Longest first, so the first match is the longest one.
            entries.sort_by_key(|entry| std::cmp::Reverse(entry.rest.len()));
        }
        Ok(rules)
    }

    fn add(&mut self, phrase: &str, what: What) -> Result<(), String> {
        let mut tokens = token::phrase(phrase);
        if tokens.is_empty() {
            return Err(format!("the phrase {phrase:?} is empty"));
        }
        let first = tokens.remove(0);
        let entries = self.phrases.entry(first).or_default();
        if !entries.iter().any(|e| e.rest == tokens && e.what == what) {
            entries.push(Entry { rest: tokens, what });
        }
        Ok(())
    }

    fn add_all(&mut self, doc: &Json, key: &str, what: What) -> Result<(), String> {
        for phrase in doc.strings(key)? {
            self.add(phrase, what.clone())?;
        }
        Ok(())
    }

    fn load_apps(&mut self, doc: &Json) -> Result<(), String> {
        for app in doc.get("apps").map(Json::items).unwrap_or_default() {
            let label = app
                .get("label")
                .and_then(Json::as_str)
                .ok_or("an app needs a \"label\"")?;
            let plain = !label.is_empty() && label.bytes().all(|b| b.is_ascii_lowercase() || b == b'_');
            if !plain || ["phone", "email", "handle"].contains(&label) || self.labels.iter().any(|l| l == label) {
                return Err(format!("the label {label:?} is taken or not lower-case letters"));
            }
            let index = self.labels.len();
            self.labels.push(label.to_owned());
            let verbs = app.strings("verbs")?;
            for (key, class) in [
                ("names", Class::Name),
                ("abbreviations", Class::Abbreviation),
                ("common_words", Class::CommonWord),
            ] {
                for name in app.strings(key)? {
                    let verb = verbs.contains(&name);
                    self.add(
                        name,
                        What::Alias {
                            app: index,
                            class,
                            verb,
                        },
                    )?;
                }
            }
            for link in app.get("links").map(Json::items).unwrap_or_default() {
                let prefix = link
                    .get("prefix")
                    .and_then(Json::as_str)
                    .ok_or("a link needs a \"prefix\"")?;
                let param = link.get("param").and_then(Json::as_str).map(str::to_lowercase);
                let ignore = link.strings("ignore")?.into_iter().map(str::to_lowercase).collect();
                self.add(
                    prefix,
                    What::Link {
                        app: index,
                        param,
                        ignore,
                    },
                )?;
            }
        }
        Ok(())
    }

    fn load_email(&mut self, doc: &Json) -> Result<(), String> {
        self.tlds
            .extend(doc.strings("tlds")?.into_iter().map(str::to_lowercase));
        self.spoken_tlds
            .extend(doc.strings("spoken_tlds")?.into_iter().map(str::to_lowercase));
        self.providers
            .extend(doc.strings("providers")?.into_iter().map(str::to_lowercase));
        Ok(())
    }

    fn load_language(&mut self, doc: &Json) -> Result<(), String> {
        if let Some((key, _)) = doc
            .members()
            .iter()
            .find(|(key, _)| !LANGUAGE_KEYS.contains(&key.as_str()))
        {
            return Err(format!("unknown key \"{key}\""));
        }
        for (key, weak) in [("digits", false), ("weak_digits", true)] {
            for (word, digits) in doc.pairs(key)? {
                if !digits_only(digits, 3) {
                    return Err(format!("\"{key}\".\"{word}\" must be one to three digits"));
                }
                self.add(
                    word,
                    What::Digit {
                        digits: digits.to_owned(),
                        weak,
                    },
                )?;
            }
        }
        for (word, digit) in doc.pairs("tens")? {
            let digit = one_digit(digit).ok_or_else(|| format!("\"tens\".\"{word}\" must be one digit"))?;
            self.add(word, What::Tens(digit))?;
        }
        for (word, digit) in doc.pairs("hundreds")? {
            let digit = one_digit(digit).ok_or_else(|| format!("\"hundreds\".\"{word}\" must be one digit"))?;
            self.add(word, What::Hundreds(digit))?;
        }
        for (word, times) in doc.pairs("multipliers")? {
            let times = one_digit(times)
                .filter(|c| ('2'..='4').contains(c))
                .ok_or_else(|| format!("\"multipliers\".\"{word}\" must be 2, 3 or 4"))?;
            self.add(word, What::Multiplier(times as u8 - b'0'))?;
        }
        for (word, symbol) in doc.pairs("symbols")? {
            let symbol = match symbol {
                "_" => '_',
                "-" => '-',
                "." => '.',
                _ => return Err(format!("\"symbols\".\"{word}\" must be \"_\", \"-\" or \".\"")),
            };
            self.add(word, What::Symbol(symbol))?;
        }
        for (key, what) in [
            ("hundred_words", What::HundredWord),
            ("connectors", What::Connector),
            ("plus", What::Plus),
            ("at_strong", What::At { strong: true }),
            ("at_weak", What::At { strong: false }),
            ("dot_strong", What::Dot { strong: true }),
            ("dot_weak", What::Dot { strong: false }),
            ("stop_locals", What::StopLocal),
            ("phone_cues", What::Cue(CUE_PHONE)),
            ("email_cues", What::Cue(CUE_EMAIL)),
            ("contact_cues", What::Cue(CUE_CONTACT)),
            ("not_phone_before", What::Cue(NOT_BEFORE)),
            ("not_phone_after", What::Cue(NOT_AFTER)),
            ("handle_words", What::HandleWord),
            ("copulas", What::Copula),
            ("joiners", What::Joiner),
            ("not_handles", What::NotHandle),
            ("closers", What::Closer),
        ] {
            self.add_all(doc, key, what)?;
        }
        let lines = doc.strings("invitations")?.into_iter().map(|line| (line, false));
        let soft = doc.strings("soft_invitations")?.into_iter().map(|line| (line, true));
        for (line, soft) in lines.chain(soft) {
            let (slot, verb) = match (line.find("{app}"), line.find("{verb}")) {
                (Some(at), None) => (at..at + 5, false),
                (None, Some(at)) => (at..at + 6, true),
                _ => return Err(format!("the invitation {line:?} needs one {{app}} or {{verb}}")),
            };
            let before = token::phrase(&line[..slot.start]);
            let after = token::phrase(&line[slot.end..]);
            if before.is_empty() && after.is_empty() {
                return Err(format!("the invitation {line:?} needs words around the app"));
            }
            let index = self.templates.len();
            match (before.last(), after.first()) {
                (Some(last), _) => self.by_before.entry(last.clone()).or_default().push(index),
                (None, Some(first)) => self.by_after.entry(first.clone()).or_default().push(index),
                (None, None) => {}
            }
            self.templates.push(Template {
                before,
                after,
                verb,
                soft,
            });
        }
        Ok(())
    }

    /// Calls `visit` with every phrase that starts at token `at` and how many
    /// tokens it covers, longest first.
    pub(crate) fn each<'a>(&'a self, tokens: &[Token], at: usize, mut visit: impl FnMut(&'a What, usize)) {
        let Some(first) = tokens.get(at) else { return };
        let Some(entries) = self.phrases.get(first.text.as_str()) else {
            return;
        };
        for entry in entries {
            let end = at + 1 + entry.rest.len();
            if end <= tokens.len()
                && entry
                    .rest
                    .iter()
                    .zip(&tokens[at + 1..end])
                    .all(|(want, token)| *want == token.text)
            {
                visit(&entry.what, 1 + entry.rest.len());
            }
        }
    }

    /// The longest phrase starting at token `at` that `pick` accepts, with
    /// the number of tokens it covers.
    pub(crate) fn find<'a, T>(
        &'a self,
        tokens: &[Token],
        at: usize,
        pick: impl Fn(&'a What) -> Option<T>,
    ) -> Option<(T, usize)> {
        let mut found = None;
        self.each(tokens, at, |what, len| {
            if found.is_none() {
                found = pick(what).map(|value| (value, len));
            }
        });
        found
    }

    /// True when a phrase of this meaning starts at token `at`; gives its
    /// length in tokens.
    pub(crate) fn is(&self, tokens: &[Token], at: usize, want: &What) -> Option<usize> {
        self.find(tokens, at, |what| (what == want).then_some(()))
            .map(|(_, len)| len)
    }

    /// True when any phrase at all starts with this token.
    pub(crate) fn knows(&self, token: &Token) -> bool {
        self.phrases.contains_key(token.text.as_str())
    }

    /// The invitation phrase around the app name at tokens `from..to`.
    pub(crate) fn invitation(&self, tokens: &[Token], from: usize, to: usize, verb: bool) -> Option<Invitation> {
        let mut best: Option<Invitation> = None;
        let before = from
            .checked_sub(1)
            .and_then(|i| self.by_before.get(tokens[i].text.as_str()));
        let after = tokens.get(to).and_then(|t| self.by_after.get(t.text.as_str()));
        for &index in before.into_iter().chain(after).flatten() {
            let template = &self.templates[index];
            if template.verb && !verb {
                continue;
            }
            let (Some(start), end) = (from.checked_sub(template.before.len()), to + template.after.len()) else {
                continue;
            };
            if end > tokens.len() {
                continue;
            }
            let same = |want: &[String], have: &[Token]| want.iter().zip(have).all(|(w, t)| *w == t.text);
            if same(&template.before, &tokens[start..from])
                && same(&template.after, &tokens[to..end])
                && best.map_or(true, |b| end - start > b.to - b.from)
            {
                best = Some(Invitation {
                    from: start,
                    to: end,
                    soft: template.soft,
                    verb: template.verb,
                });
            }
        }
        best
    }
}
