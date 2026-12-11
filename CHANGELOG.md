# Changelog

All notable changes to this crate are documented here. The format is based on
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and the crate follows
[Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.1.2] - 2026-12-11

### Changed

- Examples, docs and tests use only fictional contacts: example domains,
  sample mailboxes, demo handles and fictional phone ranges. No change to the
  library.

## [0.1.1] - 2026-12-11

### Changed

- Test corpora now use fictional or unassigned phone ranges, example domains,
  sample mailboxes and demo handles, so no test entry can point at a real
  person or account. Their shared home is
  [targa-testdata](https://github.com/targaxyz/targa-testdata). No change to
  the library.

## [0.1.0] - 2026-12-11

### Added

- First release.
- `find(text)` and `find_with(text, &Options)`: every contact in a text as a
  `targa_finding::Finding` with label, plain value, byte span, confidence and
  reasons; sorted, never overlapping.
- Phone numbers in digits, in words, mixed, or separated digit by digit, with
  digits of any script, keycap emoji and circled digits; number words in
  English, Spanish, Portuguese, Russian and Chinese.
- Emails, plain and disguised: "at"/"dot" as words or in brackets, spaced
  symbols, spaced letters, and the words used in the five languages.
- Messenger apps (WhatsApp, Telegram, Signal, WeChat, LINE, Instagram,
  Snapchat, Kik): names and short forms with a handle or number, invitation
  phrases, and the apps' own links. One finding for an app and its handle.
- `Options`: each family on or off, a minimum confidence, and an `AllowList`
  of the platform's own phone numbers, emails, handles and domains.
- `labels()`: the labels a finding can carry.
- Rules as data: `data/apps.json`, `data/email.json` and one file per
  language under `data/languages/`, embedded and checked at build time.
- Four corpora under `tests/` (670 honest lines, 603 lines that share a
  contact) that `cargo test` replays.
- Optional `serde` feature, passed through to `targa-finding`.
- Linear time on any input and no panics: hand-written scanners instead of
  regular expressions, a test with pathological inputs and a fuzz target.

[Unreleased]: https://github.com/targaxyz/targa-contacts-rs/compare/v0.1.1...HEAD
[0.1.1]: https://github.com/targaxyz/targa-contacts-rs/compare/v0.1.0...v0.1.1
[0.1.0]: https://github.com/targaxyz/targa-contacts-rs/releases/tag/v0.1.0
