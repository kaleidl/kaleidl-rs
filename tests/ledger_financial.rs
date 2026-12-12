//! The financial-instrument form of the Chinese ledger numerals (MN 112
//! "Ledger numerals", the ledger-conventions amendment). Two ledger
//! conventions exist, and they are distinct built-ins:
//!
//! * `chinese_ledger` — the counter form, which drops its lone unit before
//!   the tens marker: 10 拾, 11 拾壹, as CLDR's zh
//!   `%spellout-cardinal-financial` rules it (`10: 拾[>>]`);
//! * `chinese_ledger_financial` — the financial-instrument form, where the
//!   tens position carries its unit: 10 壹拾, 11 壹拾壹, 19 壹拾玖, 20 贰拾.
//!
//! The leading unit is a tens-position rule only: the hundreds and
//! thousands never drop theirs, so 100 reads 壹佰 and 1000 壹仟. The rest
//! of the composition — the 零 that marks an empty position, 105
//! 壹佰零伍 — is the ordinary CJK grammar, cross-checked here against
//! CLDR's zh `%spellout-cardinal` (common/rbnf/zh.xml).

use kaleidl::{builtin_sequence, format_number, sequence_value};

/// The financial form at the positions the amendment is asked about.
const FINANCIAL: [(usize, &str); 20] = [
    (1, "壹"),
    (9, "玖"),
    (10, "壹拾"),
    (11, "壹拾壹"),
    (15, "壹拾伍"),
    (19, "壹拾玖"),
    (20, "贰拾"),
    (21, "贰拾壹"),
    (99, "玖拾玖"),
    (100, "壹佰"),
    (105, "壹佰零伍"),
    (110, "壹佰壹拾"),
    (111, "壹佰壹拾壹"),
    (190, "壹佰玖拾"),
    (200, "贰佰"),
    (1000, "壹仟"),
    (1001, "壹仟零壹"),
    (1010, "壹仟零壹拾"),
    (1100, "壹仟壹佰"),
    (1260, "壹仟贰佰陆拾"),
];

/// The same positions in CLDR's zh `%spellout-cardinal` — the ordinary
/// numerals, whose composition the financial form shares.
const CLDR_ORDINARY: [(usize, &str); 20] = [
    (1, "一"),
    (9, "九"),
    (10, "十"),
    (11, "十一"),
    (15, "十五"),
    (19, "十九"),
    (20, "二十"),
    (21, "二十一"),
    (99, "九十九"),
    (100, "一百"),
    (105, "一百零五"),
    (110, "一百一十"),
    (111, "一百一十一"),
    (190, "一百九十"),
    (200, "二百"),
    (1000, "一千"),
    (1001, "一千零一"),
    (1010, "一千零一十"),
    (1100, "一千一百"),
    (1260, "一千二百六十"),
];

const FORMAT: &str = "chinese_ledger_financial";
const CLASS: &str = "ChineseLedgerFinancialNumericSequence";

fn render(fmt: &str, number: usize) -> String {
    format_number(fmt, number).unwrap_or_else(|err| panic!("{fmt} at {number}: {err}"))
}

/// The ledger form of an ordinary numeral character: the digit and marker
/// tables are the only difference between the two conventions, so 零 and
/// the group markers carry over unchanged.
fn ledger_character(character: char) -> char {
    match character {
        '一' => '壹',
        '二' => '贰',
        '三' => '叁',
        '四' => '肆',
        '五' => '伍',
        '六' => '陆',
        '七' => '柒',
        '八' => '捌',
        '九' => '玖',
        '十' => '拾',
        '百' => '佰',
        '千' => '仟',
        '零' | '万' | '亿' => character,
        other => panic!("{other} is not a Chinese numeral character"),
    }
}

/// The financial form derived from CLDR's ordinary compound: the ledger
/// table substituted, and the unit the ordinary form drops before the
/// tens marker restored.
fn financial_from_ordinary(ordinary: &str) -> String {
    let ledger: String = ordinary.chars().map(ledger_character).collect();
    if ledger.starts_with('拾') {
        format!("壹{ledger}")
    } else {
        ledger
    }
}

#[test]
fn the_financial_form_renders_the_amendment_positions() {
    for (number, expected) in FINANCIAL {
        assert_eq!(render(FORMAT, number), expected, "financial at {number}");
    }
}

#[test]
fn the_financial_form_composes_as_cldr_s_ordinary_cardinal() {
    // CLDR's zh `%spellout-cardinal` gives these compounds for the common
    // numerals — including the 零 that marks an empty position (105
    // 一百零五, 1010 一千零一十). The financial ledger form is that
    // composition over the ledger table, plus the unit before the tens
    // marker: nothing else in it is specific to the financial convention.
    for ((number, ordinary), (_, expected)) in CLDR_ORDINARY.iter().zip(FINANCIAL) {
        assert_eq!(
            financial_from_ordinary(ordinary),
            *expected,
            "the financial form of CLDR's {number}"
        );
        assert_eq!(render(FORMAT, *number), *expected, "financial at {number}");
    }
}

#[test]
fn the_leading_unit_is_a_tens_position_rule() {
    // The hundreds and thousands carry their unit in every convention, so
    // the financial rule adds nothing there — 壹佰, never 壹壹佰.
    assert_eq!(render(FORMAT, 100), "壹佰");
    assert_eq!(render(FORMAT, 200), "贰佰");
    assert_eq!(render(FORMAT, 1000), "壹仟");
    assert_eq!(render(FORMAT, 1260), "壹仟贰佰陆拾");
    // The tens position is where the two conventions part: the counter
    // form drops the lone unit, the financial form keeps it.
    for (number, counter, financial) in [
        (10, "拾", "壹拾"),
        (11, "拾壹", "壹拾壹"),
        (19, "拾玖", "壹拾玖"),
        (110, "壹佰拾", "壹佰壹拾"),
    ] {
        assert_eq!(render("chinese_ledger", number), counter);
        assert_eq!(render(FORMAT, number), financial);
    }
    // Above the tens of a group the unit is not 1 and nothing is added.
    for (number, same) in [(20, "贰拾"), (90, "玖拾"), (1260, "壹仟贰佰陆拾")] {
        assert_eq!(render("chinese_ledger", number), same);
        assert_eq!(render(FORMAT, number), same);
    }
}

#[test]
fn the_two_ledger_conventions_differ_only_in_the_tens_unit_and_the_zero() {
    // Across a whole group: dropping the 零 marks and the unit the
    // financial form puts before 拾 turns it back into the counter form.
    for number in 1..=9999usize {
        let financial = render(FORMAT, number);
        let reduced = financial.replace('零', "").replace("壹拾", "拾");
        assert_eq!(
            reduced,
            render("chinese_ledger", number),
            "the two ledger forms at {number}"
        );
    }
}

#[test]
fn the_financial_form_marks_the_group_markers() {
    // The markers 拾佰仟 within a group, then 万 and 亿 above it, with the
    // same 零 rule at a group boundary — and an entirely empty group left
    // unspoken (壹亿, not 壹亿万年).
    for (number, expected) in [
        (10000u32, "壹万"),
        (10001, "壹万零壹"),
        (10010, "壹万零壹拾"),
        (12345, "壹万贰仟叁佰肆拾伍"),
        (100000, "壹拾万"),
        (100000000, "壹亿"),
        (100000001, "壹亿零壹"),
    ] {
        assert_eq!(render(FORMAT, number as usize), expected);
    }
}

#[test]
fn the_group_markers_compose_in_every_cjk_grammar() {
    // The 10^4 and 10^8 markers belong to the shared grammar, so the
    // common numerals compose them too — above the 9999 the three
    // in-group markers reach on their own.
    for (fmt, expected) in [
        ("chinese", "一万二千三百四十五"),
        ("japanese", "一万二千三百四十五"),
        ("korean", "일만이천삼백사십오"),
        ("chinese_ledger", "壹万贰仟叁佰肆拾伍"),
        (FORMAT, "壹万贰仟叁佰肆拾伍"),
    ] {
        assert_eq!(render(fmt, 12345), expected, "{fmt} at 12345");
    }
    for (fmt, expected) in [
        ("chinese", "一亿"),
        ("japanese", "一億"),
        ("korean", "일억"),
        ("chinese_ledger", "壹亿"),
        (FORMAT, "壹亿"),
    ] {
        assert_eq!(render(fmt, 100000000), expected, "{fmt} at 100000000");
    }
}

#[test]
fn the_registry_class_declares_the_financial_format() {
    let sequence = builtin_sequence(CLASS).unwrap_or_else(|| panic!("{CLASS} is a builtin"));
    assert_eq!(sequence.instance_type, "NumericSequence");
    assert_eq!(sequence.name, CLASS);
    assert_eq!(sequence.prop_str("format"), Some(FORMAT));
    // The registry sequence renders the format's own values: the class is
    // the format's public face.
    for (number, expected) in FINANCIAL {
        assert_eq!(
            sequence_value(&sequence, number, None).expect("a registry value"),
            expected,
            "{CLASS} at {number}"
        );
    }
}

#[test]
fn the_financial_form_rejects_non_positive_values() {
    assert!(format_number(FORMAT, 0).is_err());
    // The counter form is untouched: it keeps its own class and its own
    // tens rule.
    assert_eq!(
        builtin_sequence("ChineseLedgerNumericSequence")
            .and_then(|sequence| sequence.prop_str("format").map(str::to_string)),
        Some("chinese_ledger".to_string())
    );
}
