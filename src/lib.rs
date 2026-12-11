//! Find attempts to move a conversation off a platform.
//!
//! Most romance, investment and job scams start the same way: "let's talk
//! somewhere else". This crate reads a message and returns every phone
//! number, email address and messenger handle or invitation in it, including
//! the ones written to get past a filter: digits as words, digits spaced out,
//! "sampleuser at gmail dot com", "add me on whatsapp", `wa.me` links.
//!
//! It works on plain strings and assumes no platform. Every result is a
//! [`Finding`] with a label, the contact in its plain form, where it sits in
//! the text, how sure the crate is and why.
//!
//! ```
//! use targa_contacts::{find, Confidence};
//!
//! let found = find("call me on nine one two 555 0100 or sampleuser (at) gmail (dot) com");
//!
//! assert_eq!(found[0].label, "phone");
//! assert_eq!(found[0].value, "9125550100");
//! assert_eq!(found[0].confidence, Confidence::High);
//! assert!(found[0].has_reason("mixed_digits_and_words"));
//!
//! assert_eq!(found[1].label, "email");
//! assert_eq!(found[1].value, "sampleuser@gmail.com");
//!
//! // Honest numbers are left alone.
//! assert!(find("order 4471902288317 ships on 2026-12-11 for $1,299.00").is_empty());
//! ```
//!
//! # Labels
//!
//! `phone`, `email`, `handle` (an @handle with no app named) and one label
//! per messenger app in the rule files: `whatsapp`, `telegram`, `signal`,
//! `wechat`, `line`, `instagram`, `snapchat`, `kik`. See [`labels`].
//!
//! # Rules as data
//!
//! App names and links, number words, "at" and "dot" words and invitation
//! phrases live in JSON files under `data/`, embedded when the crate is
//! built. Adding a language or an app is adding or editing a file there; the
//! README describes the format.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

mod apps;
mod email;
mod json;
mod phone;
mod rules;
mod scan;
mod token;

use std::collections::BTreeMap;
use std::sync::OnceLock;

pub use targa_finding::{Confidence, Finding, Kind, Reason, Span};

use rules::Rules;
use scan::{Candidate, Scan};

/// The rule files under `data/`, listed by the build script.
static FILES: &[(&str, &str)] = include!(concat!(env!("OUT_DIR"), "/data_files.rs"));

fn rules() -> &'static Rules {
    static RULES: OnceLock<Rules> = OnceLock::new();
    // The build script loads the same files with the same code and fails the
    // build on any error, so this cannot fail in a crate that compiled.
    RULES.get_or_init(|| Rules::load(FILES).unwrap_or_default())
}

/// Contacts that are the platform's own and are never reported: the support
/// line, the help address, the official accounts.
///
/// ```
/// use targa_contacts::{find_with, AllowList, Options};
///
/// let options = Options {
///     allow: AllowList {
///         phones: vec!["+1 800 555 0199".into()],
///         emails: vec!["help@example.com".into()],
///         handles: vec!["@example_support".into()],
///         domains: vec!["example.com".into()],
///     },
///     ..Options::default()
/// };
/// let text = "Call 1-800-555-0199, write to billing@example.com or t.me/example_support";
/// assert!(find_with(text, &options).is_empty());
/// ```
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AllowList {
    /// Phone numbers, in any format. Only the digits are compared, and a
    /// number matches with or without its country code as long as seven or
    /// more digits agree from the end.
    pub phones: Vec<String>,
    /// Email addresses; case does not matter.
    pub emails: Vec<String>,
    /// Handles, with or without "@"; case does not matter. They are allowed
    /// under every app and as a bare @handle.
    pub handles: Vec<String>,
    /// Domains whose email addresses are all allowed, subdomains included.
    pub domains: Vec<String>,
}

/// What to look for and what to leave out.
///
/// ```
/// use targa_contacts::{find_with, Confidence, Options};
///
/// let options = Options {
///     emails: false,
///     min_confidence: Confidence::Medium,
///     ..Options::default()
/// };
/// let found = find_with("sampleuser@example.org or +1 912 555 0100", &options);
/// assert_eq!(found.len(), 1);
/// assert_eq!(found[0].value, "+19125550100");
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Options {
    /// Report phone numbers. On by default.
    pub phones: bool,
    /// Report email addresses. On by default.
    pub emails: bool,
    /// Report messenger apps: names with a handle or number, invitations and
    /// app links. On by default. When off, a number next to an app name is
    /// still reported as a `phone`.
    pub messengers: bool,
    /// Report @handles that name no app. On by default.
    pub handles: bool,
    /// Leave out findings below this confidence. `Low` by default, which
    /// reports everything.
    pub min_confidence: Confidence,
    /// The platform's own contacts, never reported.
    pub allow: AllowList,
}

impl Default for Options {
    /// Everything on, every confidence, nothing allowed.
    ///
    /// ```
    /// use targa_contacts::{Confidence, Options};
    /// let options = Options::default();
    /// assert!(options.phones && options.emails && options.messengers && options.handles);
    /// assert_eq!(options.min_confidence, Confidence::Low);
    /// ```
    fn default() -> Self {
        Options {
            phones: true,
            emails: true,
            messengers: true,
            handles: true,
            min_confidence: Confidence::Low,
            allow: AllowList::default(),
        }
    }
}

/// Finds every contact in `text` with the default options.
///
/// The findings are sorted by where they start and never overlap. Each has
/// `kind` [`Kind::Contact`], a label (see [`labels`]), the contact in plain
/// form as `value` (a phone number as digits, with a leading "+" when one was
/// written; an email in lower case; a handle without "@"; empty for an
/// invitation that gives no handle), and a byte `span` into `text`.
///
/// ```
/// use targa_contacts::find;
///
/// let text = "加我微信 abc_123 吧";
/// let found = find(text);
/// assert_eq!(found[0].label, "wechat");
/// assert_eq!(found[0].value, "abc_123");
/// assert_eq!(found[0].span.unwrap().slice(text), Some("加我微信 abc_123"));
/// assert!(found[0].has_reason("invitation_phrase"));
/// ```
pub fn find(text: &str) -> Vec<Finding> {
    find_with(text, &Options::default())
}

/// Finds every contact in `text` with the given options.
///
/// Never panics, and the time taken grows in step with the length of `text`.
///
/// ```
/// use targa_contacts::{find_with, Options};
///
/// let options = Options { messengers: false, ..Options::default() };
/// let found = find_with("wa: +1 912 555 0100", &options);
/// assert_eq!(found[0].label, "phone");
/// ```
pub fn find_with(text: &str, options: &Options) -> Vec<Finding> {
    let rules = rules();
    let scan = Scan::new(text, rules);
    let runs = phone::runs(&scan);
    let mut candidates: Vec<Candidate> = Vec::new();
    if options.messengers || options.handles {
        candidates.extend(apps::candidates(&scan, &runs, options.messengers, options.handles));
    }
    if options.emails {
        candidates.extend(email::candidates(&scan));
    }
    if options.phones {
        candidates.extend(runs.iter().filter_map(|run| phone::candidate(&scan, run)));
    }
    let allow = Allowed::new(&options.allow);
    let floor = level_of(options.min_confidence);
    candidates.retain(|c| c.level >= floor && c.start < c.end && !allow.covers(c));
    // The stronger finding wins where two overlap: an app with its number
    // over the number alone, an email over the handle inside it.
    candidates
        .sort_by(|a, b| (b.rank, b.level, b.end - b.start, a.start).cmp(&(a.rank, a.level, a.end - a.start, b.start)));
    let mut kept: BTreeMap<usize, Candidate> = BTreeMap::new();
    for candidate in candidates {
        let before = kept
            .range(..=candidate.start)
            .next_back()
            .is_some_and(|(_, k)| k.end > candidate.start);
        let after = kept
            .range(candidate.start..)
            .next()
            .is_some_and(|(&start, _)| start < candidate.end);
        if !before && !after {
            kept.insert(candidate.start, candidate);
        }
    }
    kept.into_values().map(finding).collect()
}

/// The labels a finding can carry: `phone`, `email`, `handle`, then one per
/// app in `data/apps.json`.
///
/// ```
/// let labels = targa_contacts::labels();
/// assert_eq!(&labels[..3], ["phone", "email", "handle"]);
/// assert!(labels.contains(&"whatsapp"));
/// ```
pub fn labels() -> Vec<&'static str> {
    let mut labels = vec!["phone", "email", "handle"];
    labels.extend(rules().labels.iter().map(String::as_str));
    labels
}

fn level_of(confidence: Confidence) -> u8 {
    match confidence {
        Confidence::Low => 1,
        Confidence::Medium => 2,
        Confidence::High => 3,
    }
}

fn finding(candidate: Candidate) -> Finding {
    let confidence = match candidate.level {
        3 => Confidence::High,
        2 => Confidence::Medium,
        _ => Confidence::Low,
    };
    let mut finding = Finding::new(Kind::Contact, candidate.label, candidate.value)
        .at(Span::new(candidate.start, candidate.end))
        .confidence(confidence);
    let mut seen: Vec<&str> = Vec::new();
    for code in candidate.reasons {
        if !seen.contains(&code) {
            seen.push(code);
            finding = finding.because(code, detail(code));
        }
    }
    finding
}

/// The sentence that goes with a reason code.
fn detail(code: &str) -> &'static str {
    match code {
        "plain_number" => "Written in a common phone number format.",
        "international_prefix" => "Starts with a plus sign and a country code.",
        "bare_digits" => "A run of digits as long as a phone number, with nothing else to go on.",
        "digits_as_words" => "The digits are written as words.",
        "mixed_digits_and_words" => "Digits and number words are mixed.",
        "spaced_digits" => "The digits are separated one by one.",
        "emoji_digits" => "The digits are written as emoji or styled characters.",
        "unicode_digits" => "The digits are not the plain ASCII ones.",
        "invitation_phrase" => "A phrase asking to call, write or add stands next to it.",
        "app_named" => "A messaging app is named next to it.",
        "app_link" => "A link in the app's own form.",
        "plain_email" => "An email address written plainly.",
        "spelled_out_email" => "The @ or a dot is written as a word or in brackets.",
        "spaced_email" => "The @ or a dot is set apart with spaces.",
        "spaced_letters" => "The letters are spaced out one by one.",
        "at_handle" => "A handle that starts with @.",
        _ => "",
    }
}

/// The allow list in the form it is compared in.
struct Allowed {
    phones: Vec<String>,
    emails: Vec<String>,
    handles: Vec<String>,
    domains: Vec<String>,
}

impl Allowed {
    fn new(list: &AllowList) -> Self {
        let lower = |items: &[String], cut: &[char]| -> Vec<String> {
            items
                .iter()
                .map(|s| s.trim().trim_start_matches(cut).to_lowercase())
                .filter(|s| !s.is_empty())
                .collect()
        };
        Allowed {
            phones: list
                .phones
                .iter()
                .map(|p| digits(p))
                .filter(|p| !p.is_empty())
                .collect(),
            emails: lower(&list.emails, &[]),
            handles: lower(&list.handles, &['@']),
            domains: lower(&list.domains, &['@', '.']),
        }
    }

    fn covers(&self, candidate: &Candidate) -> bool {
        let value = candidate.value.to_lowercase();
        if value.is_empty() {
            return false;
        }
        if candidate.label == "email" {
            let domain = value.rsplit('@').next().unwrap_or("");
            return self.emails.contains(&value)
                || self
                    .domains
                    .iter()
                    .any(|d| domain == d || domain.strip_suffix(d.as_str()).is_some_and(|rest| rest.ends_with('.')));
        }
        if self.handles.contains(&value) {
            return true;
        }
        let number = digits(&value);
        number.len() + 1 >= value.len()
            && number.len() >= 7
            && self.phones.iter().any(|allowed| {
                let (short, long) = if allowed.len() <= number.len() {
                    (allowed, &number)
                } else {
                    (&number, allowed)
                };
                short.len() >= 7 && long.ends_with(short.as_str())
            })
    }
}

/// The ASCII digits of a phone number in any format, any digit script.
fn digits(text: &str) -> String {
    text.chars()
        .filter_map(|c| token::digit(c).map(|(value, _)| (b'0' + value) as char))
        .collect()
}

/// Runs the examples in the README as tests.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
struct ReadmeExamples;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rule_files_load() {
        let rules = Rules::load(FILES).expect("the rule files are valid");
        assert_eq!(rules.labels.len(), 8);
        assert!(FILES.iter().any(|(name, _)| *name == "languages/zh.json"));
    }

    #[test]
    fn bad_rule_files_are_refused() {
        let apps = r#"{"version": 1, "apps": [{"label": "x", "names": ["x"]}]}"#;
        for (name, text) in [
            ("apps.json", r#"{"version": 2, "apps": []}"#),
            (
                "apps.json",
                r#"{"version": 1, "apps": [{"label": "phone", "names": ["x"]}]}"#,
            ),
            ("apps.json", r#"{"version": 1, "apps": [{"names": ["x"]}]}"#),
            ("other.json", r#"{"version": 1}"#),
            ("languages/xx.json", r#"{"version": 1, "digit": {"one": "1"}}"#),
            ("languages/xx.json", r#"{"version": 1, "digits": {"one": "x"}}"#),
            ("languages/xx.json", r#"{"version": 1, "tens": {"twenty": "20"}}"#),
            ("languages/xx.json", r#"{"version": 1, "invitations": ["add me"]}"#),
            ("languages/xx.json", r#"{"version": 1, "invitations": ["{app}"]}"#),
            ("languages/xx.json", r#"{"version": 1, "phone_cues": [""]}"#),
            ("languages/xx.json", r#"{"version": 1, "phone_cues": "call"}"#),
            ("languages/xx.json", "{"),
        ] {
            assert!(
                Rules::load(&[("apps.json", apps), (name, text)][usize::from(name == "apps.json")..]).is_err(),
                "{text}"
            );
        }
        assert!(Rules::load(&[]).is_err());
        assert!(Rules::load(&[("apps.json", apps)]).is_ok());
    }
}
