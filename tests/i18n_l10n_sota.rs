use kaleidl::{builtin_sequence, resolve_message, sequence_value, Bindings};
use std::collections::HashMap;

#[test]
fn fluent_selector_exact_match_and_default() {
    let mut labels = HashMap::new();
    labels.insert(
        "fr_ordinal".into(),
        "{ $n -> [1] 1er *[other] { $n }e }".into(),
    );
    let b1 = Bindings {
        n: Some("1".into()),
        pn: None,
        h: None,
        parent: None,
        self_: None,
        labels: &labels,
    };
    let b2 = Bindings {
        n: Some("2".into()),
        pn: None,
        h: None,
        parent: None,
        self_: None,
        labels: &labels,
    };
    assert_eq!(resolve_message("{fr_ordinal}", &b1).unwrap(), "1er");
    assert_eq!(resolve_message("{fr_ordinal}", &b2).unwrap(), "2e");
}

#[test]
fn national_standards_character_sequences() {
    let iroha = builtin_sequence("KatakanaIrohaCharacterSequence").unwrap();
    assert_eq!(sequence_value(&iroha, 1, None).unwrap(), "イ");
    assert_eq!(sequence_value(&iroha, 2, None).unwrap(), "ロ");
    assert_eq!(sequence_value(&iroha, 3, None).unwrap(), "ハ");
    assert_eq!(sequence_value(&iroha, 47, None).unwrap(), "ス");

    let katakana = builtin_sequence("KatakanaCharacterSequence").unwrap();
    assert_eq!(sequence_value(&katakana, 1, None).unwrap(), "ア");
    assert_eq!(sequence_value(&katakana, 2, None).unwrap(), "イ");
    assert_eq!(sequence_value(&katakana, 46, None).unwrap(), "ン");

    let hangul = builtin_sequence("HangulCharacterSequence").unwrap();
    assert_eq!(sequence_value(&hangul, 1, None).unwrap(), "가");
    assert_eq!(sequence_value(&hangul, 2, None).unwrap(), "나");
    assert_eq!(sequence_value(&hangul, 3, None).unwrap(), "다");
    assert_eq!(sequence_value(&hangul, 14, None).unwrap(), "하");

    let abjad = builtin_sequence("ArabicAbjadCharacterSequence").unwrap();
    assert_eq!(abjad.prop_str("char_direction"), Some("rtl"));
    assert_eq!(sequence_value(&abjad, 1, None).unwrap(), "أ");
    assert_eq!(sequence_value(&abjad, 2, None).unwrap(), "ب");
    assert_eq!(sequence_value(&abjad, 3, None).unwrap(), "ج");
    assert_eq!(sequence_value(&abjad, 28, None).unwrap(), "غ");
}
