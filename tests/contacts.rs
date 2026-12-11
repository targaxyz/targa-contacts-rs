//! What the crate finds, case by case.

use targa_contacts::{find, find_with, labels, AllowList, Confidence, Finding, Kind, Options};

/// The findings as `label value` strings.
fn found(text: &str) -> Vec<String> {
    find(text).iter().map(|f| format!("{} {}", f.label, f.value)).collect()
}

fn one(text: &str) -> Finding {
    let mut all = find(text);
    assert_eq!(all.len(), 1, "{text:?} gave {all:?}");
    all.remove(0)
}

fn codes(finding: &Finding) -> Vec<&str> {
    finding.reasons.iter().map(|r| r.code.as_str()).collect()
}

/// No finding of medium or high confidence.
fn quiet(text: &str) {
    let loud: Vec<Finding> = find(text)
        .into_iter()
        .filter(|f| f.confidence >= Confidence::Medium)
        .collect();
    assert!(loud.is_empty(), "{text:?} gave {loud:?}");
}

#[test]
fn phones_in_digits() {
    for (text, value, confidence) in [
        ("+1 (912) 555-0100", "+19125550100", Confidence::High),
        ("(912) 555-0100", "9125550100", Confidence::High),
        ("912-555-0100", "9125550100", Confidence::High),
        ("912.555.0100", "9125550100", Confidence::High),
        ("912/555/0100", "9125550100", Confidence::High),
        ("912 555 0100", "9125550100", Confidence::Medium),
        ("+44 7700 900123", "+447700900123", Confidence::High),
        ("07700 900123", "07700900123", Confidence::Medium),
        ("+7 912 555-01-07", "+79125550107", Confidence::High),
        ("8 (912) 555-01-07", "89125550107", Confidence::High),
        ("154 0015 4000", "15400154000", Confidence::Medium),
        ("06 39 98 56 18", "0639985618", Confidence::Medium),
        ("9125550100", "9125550100", Confidence::Low),
        ("call me 9125550100", "9125550100", Confidence::Medium),
        ("call me on 912 555 0100", "9125550100", Confidence::High),
        ("555-0100", "5550100", Confidence::Low),
    ] {
        let finding = one(text);
        assert_eq!(
            (finding.label.as_str(), finding.value.as_str()),
            ("phone", value),
            "{text}"
        );
        assert_eq!(finding.confidence, confidence, "{text}");
        assert_eq!(finding.kind, Kind::Contact);
    }
}

#[test]
fn phones_in_words_and_tricks() {
    for (text, value, code) in [
        ("nine 1 two 555 0100", "9125550100", "mixed_digits_and_words"),
        (
            "nine one two five five five zero one zero zero",
            "9125550100",
            "digits_as_words",
        ),
        (
            "nine one two five five five oh one oh oh",
            "9125550100",
            "digits_as_words",
        ),
        (
            "nine one two double five five o one double o",
            "9125550100",
            "digits_as_words",
        ),
        (
            "nine one two triple 5 zero one zero zero",
            "9125550100",
            "digits_as_words",
        ),
        (
            "one eight hundred five five five zero one nine nine",
            "18005550199",
            "digits_as_words",
        ),
        (
            "nine twelve, five five five, oh one twenty four",
            "9125550124",
            "digits_as_words",
        ),
        ("six4six 555 zero1 two8", "6465550128", "mixed_digits_and_words"),
        ("9 1 2 5 5 5 0 1 0 0", "9125550100", "spaced_digits"),
        ("9-1-2-5-5-5-0-1-0-0", "9125550100", "spaced_digits"),
        ("9.1.2.5.5.5.0.1.0.0", "9125550100", "spaced_digits"),
        ("1️⃣5️⃣4️⃣0️⃣0️⃣1️⃣5️⃣4️⃣0️⃣0️⃣0️⃣", "15400154000", "emoji_digits"),
        ("①⑤④⓪⓪①⑤④⓪⓪⓪", "15400154000", "emoji_digits"),
        (
            "siete cinco cero, cinco cinco cinco, cero dos tres",
            "750555023",
            "digits_as_words",
        ),
        (
            "más treinta y cuatro 750 555 018",
            "+34750555018",
            "mixed_digits_and_words",
        ),
        (
            "dois zero nove oito sete meia cinco zero um zero quatro",
            "20987650104",
            "digits_as_words",
        ),
        (
            "восемь девятьсот семьдесят 555 ноль один двенадцать",
            "89705550112",
            "mixed_digits_and_words",
        ),
        (
            "плюс семь девять семь ноль пять пять пять ноль один один три",
            "+79705550113",
            "digits_as_words",
        ),
        ("幺五四零零一五四零零零", "15400154000", "digits_as_words"),
        ("一五四 0015 四零一一", "15400154011", "mixed_digits_and_words"),
    ] {
        let finding = one(text);
        assert_eq!(
            (finding.label.as_str(), finding.value.as_str()),
            ("phone", value),
            "{text}"
        );
        assert!(finding.has_reason(code), "{text}: {:?}", codes(&finding));
        assert_eq!(finding.confidence, Confidence::High, "{text}");
    }
    // Seven digits is a local number: possible, less sure.
    let short = one("5 5 5 - 0 1 0 0");
    assert_eq!(
        (short.value.as_str(), short.confidence),
        ("5550100", Confidence::Medium)
    );
}

#[test]
fn digits_of_other_scripts() {
    let fullwidth = one("电话：１５４００１５４０００");
    assert_eq!(fullwidth.value, "15400154000");
    assert!(fullwidth.has_reason("unicode_digits"));
    let arabic = one("call ٩١٢٥٥٥٠١٢٩ please");
    assert_eq!(arabic.value, "9125550129");
    assert_eq!(arabic.confidence, Confidence::Medium);
}

#[test]
fn emails() {
    for (text, value, code) in [
        ("sampleuser@gmail.com", "sampleuser@gmail.com", "plain_email"),
        (
            "Sample.User+x@Mail.Example.com.",
            "sample.user+x@mail.example.com",
            "plain_email",
        ),
        (
            "sampleuser at gmail dot com",
            "sampleuser@gmail.com",
            "spelled_out_email",
        ),
        (
            "sampleuser(at)gmail(dot)com",
            "sampleuser@gmail.com",
            "spelled_out_email",
        ),
        (
            "sampleuser [at] gmail [dot] com",
            "sampleuser@gmail.com",
            "spelled_out_email",
        ),
        (
            "sampleuser {at} gmail {dot} com",
            "sampleuser@gmail.com",
            "spelled_out_email",
        ),
        ("sampleuser @ gmail . com", "sampleuser@gmail.com", "spaced_email"),
        (
            "sampleuser AT gmail DOT com",
            "sampleuser@gmail.com",
            "spelled_out_email",
        ),
        ("sampleuser@gmail dot com", "sampleuser@gmail.com", "spelled_out_email"),
        ("sampleuser at gmail.com", "sampleuser@gmail.com", "spelled_out_email"),
        (
            "test dot buyer at yahoo dot com",
            "test.buyer@yahoo.com",
            "spelled_out_email",
        ),
        (
            "sampleuser arroba hotmail punto com",
            "sampleuser@hotmail.com",
            "spelled_out_email",
        ),
        (
            "sampleuser arroba gmail ponto com ponto br",
            "sampleuser@gmail.com.br",
            "spelled_out_email",
        ),
        (
            "sampleuser собака mail точка ru",
            "sampleuser@mail.ru",
            "spelled_out_email",
        ),
        ("sampleuser艾特qq点com", "sampleuser@qq.com", "spelled_out_email"),
        ("s a m p l e @ g m a i l . c o m", "sample@gmail.com", "spaced_letters"),
    ] {
        let finding = one(text);
        assert_eq!(
            (finding.label.as_str(), finding.value.as_str()),
            ("email", value),
            "{text}"
        );
        assert!(finding.has_reason(code), "{text}: {:?}", codes(&finding));
        assert_eq!(finding.confidence, Confidence::High, "{text}");
    }
    // An unknown domain behind the bare words "at" and "dot" is less sure.
    assert_eq!(one("john dot doe at example dot com").confidence, Confidence::Medium);
    assert_eq!(one("download at example dot com").confidence, Confidence::Low);
}

#[test]
fn messengers() {
    for (text, expected, confidence) in [
        ("add me on whatsapp", "whatsapp ", Confidence::Medium),
        ("my tg is @name", "telegram name", Confidence::High),
        ("wa: +1 912 555 0100", "whatsapp +19125550100", Confidence::High),
        ("text me on signal", "signal ", Confidence::Medium),
        ("weixin: abc123", "wechat abc123", Confidence::High),
        ("微信 abc123", "wechat abc123", Confidence::High),
        ("加我微信", "wechat ", Confidence::Medium),
        ("snap: anna", "snapchat anna", Confidence::Medium),
        ("IG @name", "instagram name", Confidence::High),
        ("kik me anna_92_demo", "kik anna_92_demo", Confidence::High),
        ("kik me anna", "kik anna", Confidence::Medium),
        ("v信 abc123", "wechat abc123", Confidence::High),
        ("威信abc123", "wechat abc123", Confidence::High),
        ("vx: momo9527，加一下", "wechat momo9527", Confidence::High),
        ("912 555 0100 is my whatsapp", "whatsapp 9125550100", Confidence::High),
        ("@anna_92_demo on telegram", "telegram anna_92_demo", Confidence::High),
        ("line id: mint.tea", "line mint.tea", Confidence::High),
        (
            "mi insta es @caro.dibuja.demo",
            "instagram caro.dibuja.demo",
            Confidence::High,
        ),
        (
            "me chama no zap 20 98765-0126",
            "whatsapp 20987650126",
            Confidence::High,
        ),
        ("напиши в вацап, пожалуйста", "whatsapp ", Confidence::Medium),
        ("тг @roma_it_demo", "telegram roma_it_demo", Confidence::High),
        (
            "better on signal, more private, my number +34 757 555 090",
            "signal +34757555090",
            Confidence::High,
        ),
    ] {
        let finding = one(text);
        assert_eq!(format!("{} {}", finding.label, finding.value), expected, "{text}");
        assert_eq!(finding.confidence, confidence, "{text}");
        assert!(finding.has_reason("app_named"), "{text}");
    }
    assert!(one("add me on whatsapp").has_reason("invitation_phrase"));
    assert!(one("wa: nine one two 555 0100").has_reason("mixed_digits_and_words"));
}

#[test]
fn app_links() {
    for (text, expected) in [
        ("wa.me/19125550100", "whatsapp 19125550100"),
        (
            "https://api.whatsapp.com/send?phone=447700900567 tap",
            "whatsapp 447700900567",
        ),
        ("t.me/anna_k_demo", "telegram anna_k_demo"),
        ("https://telegram.me/anna_k_demo", "telegram anna_k_demo"),
        ("tg://resolve?domain=anna_k_demo", "telegram anna_k_demo"),
        ("signal.me/#p/+19125550149", "signal +19125550149"),
        ("line.me/ti/p/~anna99_demo", "line anna99_demo"),
        (
            "https://www.instagram.com/olive_and_ink_demo/",
            "instagram olive_and_ink_demo",
        ),
        ("snapchat.com/add/anna.b.demo", "snapchat anna.b.demo"),
        ("kik.me/anna99_demo", "kik anna99_demo"),
    ] {
        let finding = one(text);
        assert_eq!(format!("{} {}", finding.label, finding.value), expected, "{text}");
        assert_eq!(codes(&finding), ["app_link"], "{text}");
        assert_eq!(finding.confidence, Confidence::High);
    }
    // A post is not a contact, and a look-alike host is not the app.
    assert!(find("https://www.instagram.com/p/Cxyz123/ check this reel").is_empty());
    assert!(found("nott.me/anna_k_demo and evilwa.me/123").is_empty());
}

#[test]
fn one_finding_for_app_and_number() {
    assert_eq!(found("whatsapp +44 7700 900123"), ["whatsapp +447700900123"]);
    assert_eq!(
        found("anna_k_demo on telegram, 912 555 0100 (whatsapp)"),
        ["telegram anna_k_demo", "whatsapp 9125550100"]
    );
    assert_eq!(
        found("email test.seller@gmail.com or snap livvy_h_demo"),
        ["email test.seller@gmail.com", "snapchat livvy_h_demo"]
    );
    // "line" here is a phone line.
    assert_eq!(found("hit my line 912 555 0133"), ["phone 9125550133"]);
}

#[test]
fn bare_handles() {
    let lead = one("find me @harbor_lights_demo");
    assert_eq!(
        (lead.label.as_str(), lead.value.as_str()),
        ("handle", "harbor_lights_demo")
    );
    assert_eq!(lead.confidence, Confidence::Medium);
    assert_eq!(codes(&lead), ["at_handle", "invitation_phrase"]);
    assert_eq!(one("thanks @anna for the help").confidence, Confidence::Low);
    assert_eq!(found("look up @quiet.harbordemo.co"), ["handle quiet.harbordemo.co"]);
}

#[test]
fn honest_numbers() {
    for text in [
        "order 4471902288317 ships tomorrow",
        "tracking number 880012345672",
        "invoice 2026121100457 attached",
        "the meeting is on 2026-12-11 at 10:30",
        "12/11/2026 or 11.12.2026",
        "from 2019 to 2024, the 2024-2025 season",
        "$1,299.00 or 1 299 000 rubles or 1.234.567",
        "population 24,870,895",
        "192.168.100.200 is the router",
        "version 10.15.7",
        "coordinates 40.7128, -74.0060",
        "ISBN 978-3-16-148410-0 and ISBN 0-306-40615-2",
        "card 4000 1234 5678 9010",
        "one two three go",
        "I have two cats and three dogs",
        "one, two, three, four, five, six, seven, eight",
        "ten nine eight seven six five four three two one liftoff",
        "1 2 3 4 5 6 7 8 9 10",
        "10 9 8 7 6 5 4 3 2 1 happy new year",
        "sudoku row 5 3 4 6 7 8 9 1 2",
        "binary 1011001110",
        "lottery numbers 04 11 23 31 38 07",
        "pages 12 14 16 18 20 22 24",
        "weight 2025550123 kg",
        "https://example.com/item/9125550100?ref=2025550123",
        "file_9125550100.jpg and user_9125550100 and #9125550100",
        "part no. 6ES7214-1AG40-0XB0",
        "uno dos tres cuatro cinco seis siete ocho",
        "tengo dos gatos y tres perros",
        "раз два три, семь раз отмерь",
        "一二三四五六七 二零二四年十二月十一日 三心二意",
        "订单号2026121100457",
        "Seattle WA 98101-1234",
    ] {
        quiet(text);
    }
}

#[test]
fn honest_words() {
    for text in [
        "I am at home. Dot the i's",
        "look at gmail",
        "look at gmail dot com for the login page",
        "sign in at the front desk",
        "see you at work. it was fun",
        "I work at google.com as an engineer",
        "I'm at risk. Net loss was 3",
        "my whatsapp is down again",
        "my telegram is not working",
        "telegram is better than signal",
        "I saw it on instagram yesterday",
        "she blocked me on whatsapp",
        "the wifi signal is weak",
        "wait in line 3 please",
        "snap decision",
        "do you have whatsapp installed on this phone",
        "telegram me gusta más que signal",
        "微信支付很方便",
        "我的微信登不上了",
        "whats up bro",
        "call me maybe",
        "we will call you tomorrow",
    ] {
        quiet(text);
    }
}

#[test]
fn spans_are_byte_ranges_into_the_original() {
    for (text, slices) in [
        ("日本語 call +1 (912) 555-0100 ありがとう", vec!["+1 (912) 555-0100"]),
        (
            "ñandú: sampleuser (at) gmail (dot) com, grüße",
            vec!["sampleuser (at) gmail (dot) com"],
        ),
        ("😀😀 加我微信 abc_123 吧 😀", vec!["加我微信 abc_123"]),
        ("号码是1️⃣5️⃣4️⃣0️⃣0️⃣1️⃣3️⃣8️⃣0️⃣1️⃣0️⃣。", vec!["1️⃣5️⃣4️⃣0️⃣0️⃣1️⃣3️⃣8️⃣0️⃣1️⃣0️⃣"]),
        (
            "привет, тг @roma_it_demo или почта demo.it@yandex.ru!",
            vec!["тг @roma_it_demo", "demo.it@yandex.ru"],
        ),
        ("é wa.me/5520987650121 é", vec!["wa.me/5520987650121"]),
        ("“nine one two 555 0100” — ok", vec!["nine one two 555 0100"]),
        ("电话：１５４００１５４０００。", vec!["１５４００１５４０００"]),
    ] {
        let got: Vec<&str> = find(text)
            .iter()
            .map(|f| f.span.unwrap().slice(text).expect("a valid span"))
            .collect();
        assert_eq!(got, slices, "{text}");
    }
}

#[test]
fn sorted_and_never_overlapping() {
    let text =
        "wa: +1 912 555 0100, tg @anna_k_demo, sampleuser@gmail.com, 9 1 2 5 5 5 0 1 0 1, t.me/anna_k_demo @other 912-555-0102";
    let all = find(text);
    assert_eq!(all.len(), 7);
    for pair in all.windows(2) {
        let (a, b) = (pair[0].span.unwrap(), pair[1].span.unwrap());
        assert!(a.end <= b.start, "{a:?} and {b:?} overlap");
    }
}

#[test]
fn families_can_be_turned_off() {
    let text = "wa: +1 912 555 0100, sampleuser@gmail.com, find me @anna_k_demo, 912-555-0102";
    let only =
        |options: Options| -> Vec<String> { find_with(text, &options).iter().map(|f| f.label.clone()).collect() };
    let none = Options {
        phones: false,
        emails: false,
        messengers: false,
        handles: false,
        ..Options::default()
    };
    assert!(only(none.clone()).is_empty());
    assert_eq!(
        only(Options {
            phones: true,
            ..none.clone()
        }),
        ["phone", "phone"]
    );
    assert_eq!(
        only(Options {
            emails: true,
            ..none.clone()
        }),
        ["email"]
    );
    assert_eq!(
        only(Options {
            messengers: true,
            ..none.clone()
        }),
        ["whatsapp"]
    );
    assert_eq!(only(Options { handles: true, ..none }), ["handle"]);
    assert_eq!(only(Options::default()), ["whatsapp", "email", "handle", "phone"]);
}

#[test]
fn minimum_confidence() {
    let text = "9125550100 thanks. Or call me on 912 555 0101";
    assert_eq!(find(text).len(), 2);
    let medium = Options {
        min_confidence: Confidence::Medium,
        ..Options::default()
    };
    assert_eq!(find_with(text, &medium).len(), 1);
}

#[test]
fn allow_list() {
    let allow = AllowList {
        phones: vec!["+1 (800) 555-0199".into()],
        emails: vec!["Help@Example.com".into()],
        handles: vec!["@Example_Support".into()],
        domains: vec!["example.org".into()],
    };
    let options = Options {
        allow,
        ..Options::default()
    };
    for text in [
        "call 1-800-555-0199",
        "call 800 555 0199",
        "wa: +1 800 555 0199",
        "one eight hundred five five five zero one nine nine",
        "help@example.com",
        "help (at) example (dot) com",
        "billing@example.org and x@mail.example.org",
        "t.me/example_support",
        "tg: @EXAMPLE_SUPPORT",
        "find me @example_support",
    ] {
        assert!(find_with(text, &options).is_empty(), "{text}");
    }
    // Close is not allowed.
    for text in [
        "call 1-800-555-0198",
        "help@example.net",
        "x@notexample.org",
        "t.me/example_support2",
    ] {
        assert_eq!(find_with(text, &options).len(), 1, "{text}");
    }
}

#[test]
fn labels_and_reasons_are_stable() {
    assert_eq!(
        labels(),
        [
            "phone",
            "email",
            "handle",
            "whatsapp",
            "telegram",
            "signal",
            "wechat",
            "line",
            "instagram",
            "snapchat",
            "kik"
        ]
    );
    let text = "wa: nine one two 555 0100, a (at) gmail (dot) com, 9 1 2 5 5 5 0 1 0 1";
    for finding in find(text) {
        assert!(!finding.reasons.is_empty());
        for reason in &finding.reasons {
            assert!(
                reason.code.bytes().all(|b| b.is_ascii_lowercase() || b == b'_'),
                "{}",
                reason.code
            );
            assert!(reason.detail.ends_with('.'), "{:?}", reason);
        }
    }
}

#[test]
fn invisible_characters_do_not_hide_or_leak() {
    // Zero-width characters inside a number, a handle and an email are
    // skipped: the value is clean, the span covers what was written.
    let text = "tg: @an\u{200b}na_k_demo";
    let handle = one(text);
    assert_eq!(handle.value, "anna_k_demo");
    assert_eq!(handle.span.unwrap().slice(text), Some(text));
    assert_eq!(one("9\u{200b}1\u{200b}2-555-01\u{2060}00").value, "9125550100");
    assert_eq!(
        one("sample\u{200b}user@gma\u{200d}il.com").value,
        "sampleuser@gmail.com"
    );
    for finding in find("signal.me/#p/1048575-\u{200b}-x t.me/anna＿k＿demo ｓａｍｐｌｅｕｓｅｒ@gmail.com")
    {
        assert!(finding.value.is_ascii(), "{finding:?}");
    }
}

#[test]
fn odd_input() {
    for text in [
        "",
        " ",
        "\n\n",
        "@",
        "+",
        "()",
        "a@",
        "@.",
        "+()",
        "wa:",
        "at dot at dot",
        "\u{200b}\u{fe0f}\u{20e3}",
    ] {
        assert!(find(text).is_empty(), "{text:?}");
    }
}
