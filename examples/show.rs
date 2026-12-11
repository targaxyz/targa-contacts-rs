//! Prints what is found in each line of standard input, or in the arguments.
//!
//!     cargo run --example show -- "call me on nine one two 555 0100"

use std::io::BufRead;

fn show(text: &str) {
    println!("{text}");
    for finding in targa_contacts::find(text) {
        let codes: Vec<&str> = finding.reasons.iter().map(|r| r.code.as_str()).collect();
        println!(
            "  {:?} {} {:?} [{}]",
            finding.confidence,
            finding.label,
            finding.value,
            codes.join(", ")
        );
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.is_empty() {
        for line in std::io::stdin().lock().lines().map_while(Result::ok) {
            show(&line);
        }
    } else {
        args.iter().for_each(|text| show(text));
    }
}
