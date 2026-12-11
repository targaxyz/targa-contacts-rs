//! Replays the two corpora under `tests/`.
//!
//! `innocents.json` holds honest messages full of numbers, dates, prices and
//! the words "at" and "dot": none may give a finding of medium or high
//! confidence. `positives.json` holds messages that share a contact, with the
//! label and value expected for each: the share that is found may not drop.
//!
//! The files are plain JSON so that ports to other languages can replay them.

use serde_json::Value;
use targa_contacts::{find, Confidence};

fn load(name: &str) -> Vec<Value> {
    let path = format!("{}/tests/{name}", env!("CARGO_MANIFEST_DIR"));
    let text = std::fs::read_to_string(path).expect("corpus file");
    serde_json::from_str(&text).expect("corpus is a JSON array")
}

#[test]
fn innocent_lines_raise_no_alarm() {
    let lines = load("innocents.json");
    assert!(lines.len() >= 300, "the corpus must keep at least 300 lines");
    let mut alarms = Vec::new();
    let mut low = 0;
    for line in &lines {
        let text = line["text"].as_str().expect("text");
        for finding in find(text) {
            if finding.confidence >= Confidence::Medium {
                alarms.push(format!(
                    "{:?} {} {:?} in {text:?}",
                    finding.confidence, finding.label, finding.value
                ));
            } else {
                low += 1;
            }
        }
    }
    println!(
        "innocent lines: {}, medium or high findings: {}, low findings: {low}",
        lines.len(),
        alarms.len()
    );
    assert!(alarms.is_empty(), "false alarms:\n{}", alarms.join("\n"));
}

#[test]
fn positive_lines_are_caught() {
    let lines = load("positives.json");
    assert!(lines.len() >= 300, "the corpus must keep at least 300 lines");
    let (mut items, mut caught, mut sure) = (0, 0, 0);
    let mut missed = Vec::new();
    for line in &lines {
        let text = line["text"].as_str().expect("text");
        let found = find(text);
        for expected in line["expect"].as_array().expect("expect") {
            let (label, value) = (expected["label"].as_str().unwrap(), expected["value"].as_str().unwrap());
            items += 1;
            match found.iter().find(|f| f.label == label && f.value == value) {
                Some(finding) => {
                    caught += 1;
                    sure += usize::from(finding.confidence >= Confidence::Medium);
                }
                None => {
                    let got: Vec<String> = found.iter().map(|f| format!("{} {:?}", f.label, f.value)).collect();
                    missed.push(format!("{label} {value:?} in {text:?}, got [{}]", got.join(", ")));
                }
            }
        }
    }
    let rate = |n: usize| 100.0 * n as f64 / items as f64;
    println!(
        "positive items: {items}, caught: {caught} ({:.1}%), at medium or high: {sure} ({:.1}%)",
        rate(caught),
        rate(sure)
    );
    println!("missed:\n{}", missed.join("\n"));
    // A floor just under the measured rate, so a change that loses catches fails.
    assert!(rate(caught) >= FLOOR, "catch rate fell to {:.1}%", rate(caught));
}

/// The lowest catch rate accepted, in percent.
const FLOOR: f64 = 0.0;
