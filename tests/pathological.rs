//! Inputs built to make a careless scanner slow. Every scanner here reads
//! each token a bounded number of times, so 100 kB of any of these takes
//! milliseconds, and four times the input takes about four times as long.
//! The limits leave room for a slow machine.

use std::time::{Duration, Instant};

use targa_contacts::find;

const SIZE: usize = 100_000;
const LIMIT: Duration = Duration::from_secs(2);

fn fill(piece: &str, size: usize) -> String {
    piece.repeat(size / piece.len() + 1)
}

const PIECES: &[&str] = &[
    // Runs of one thing.
    "1",
    "1 ",
    "12 ",
    "1-",
    "1.",
    "1,",
    "1, ",
    "1/",
    "(1)",
    "(1) ",
    "+1",
    "+1 ",
    "+",
    "(",
    ")",
    "-",
    ".",
    " ",
    "\n",
    "@",
    "@a",
    "a@",
    "a.",
    "a.a@",
    "a@a.",
    "a@a.a",
    "a @ a . a ",
    "a_",
    "/",
    ":",
    "１",
    "1\u{fe0f}\u{20e3}",
    "\u{200b}",
    // Words the rule files know.
    "at ",
    "dot ",
    "at dot ",
    "a at a dot ",
    "(at)",
    "(at",
    "[dot]",
    "arroba ",
    "punto ",
    "собака ",
    "点",
    "艾特",
    "one ",
    "oh ",
    "o ",
    "um ",
    "double ",
    "double one ",
    "twenty ",
    "twenty-",
    "hundred ",
    "nine hundred ",
    "plus ",
    "plus one ",
    "一",
    "加",
    "加一",
    "девятьсот ",
    "treinta y ",
    // App names, invitations and links.
    "wa ",
    "wa: ",
    "wa @",
    "whatsapp ",
    "whats app ",
    "add me on ",
    "add me on whatsapp ",
    "kik me ",
    "is ",
    "id ",
    "id: ",
    "my ",
    "on ",
    "微信",
    "加我微信",
    "v信",
    "t.me/",
    "t.me/a ",
    "wa.me/1",
    "https://",
    "https://t.me/",
    "api.whatsapp.com/send?",
    "api.whatsapp.com/send?a=1&",
    "www.",
    "call ",
    "call me ",
    "order ",
    // Mixtures that keep several scanners busy at once.
    "nine 1 two 555 0100 ",
    "9 1 2 5 5 5 0 1 0 0 ",
    "sampleuser at gmail dot com ",
    "wa: +1 912 555 0100 ",
    "@a_b on telegram ",
    "912 555 0100 is my whatsapp ",
    "a.b-c_d@",
    "1 one (2) two +3 ",
];

#[test]
fn long_inputs_finish_fast() {
    for piece in PIECES {
        let input = fill(piece, SIZE);
        let start = Instant::now();
        let found = find(&input);
        let took = start.elapsed();
        assert!(took < LIMIT, "{piece:?} repeated took {took:?}");
        assert!(found.len() <= input.len());
    }
}

#[test]
fn time_grows_in_step_with_length() {
    // The better of two runs, to keep a busy machine from failing the test.
    let time = |input: &str| {
        (0..2)
            .map(|_| (Instant::now(), find(input)).0.elapsed())
            .min()
            .unwrap_or_default()
    };
    for piece in PIECES {
        let small = time(&fill(piece, SIZE));
        let large = time(&fill(piece, SIZE * 4));
        // Linear is 4 times; quadratic would be 16. Short runs are noisy, so
        // only a clear break of the bound fails.
        let bound = small * 10 + Duration::from_millis(40);
        assert!(large < bound, "{piece:?}: {small:?} for 100 kB, {large:?} for 400 kB");
    }
}

#[test]
fn one_long_token_of_each_kind() {
    for c in ['a', '1', '一', '.', '@', 'я', '１', '٣'] {
        let input: String = std::iter::repeat(c).take(SIZE).collect();
        let start = Instant::now();
        find(&input);
        assert!(start.elapsed() < LIMIT, "{c:?}");
    }
}
