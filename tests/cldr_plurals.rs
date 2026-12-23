use kaleidl::resolve_message;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::OnceLock;

/// Locates the sealed rhoella-cldr data package (the CLDR plural
/// tables): the `RHOELLA_CLDR_DATA` variable first, then the fleet
/// checkout layout.rhoella/rhoella-cldr/data.
fn cldr_data() -> PathBuf {
    static DIR: OnceLock<PathBuf> = OnceLock::new();
    DIR.get_or_init(|| {
        if let Ok(env) = std::env::var("RHOELLA_CLDR_DATA") {
            if !env.is_empty() {
                return PathBuf::from(env);
            }
        }
        let mut candidate = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        for _ in 0..3 {
            candidate.pop();
            let dir = candidate.join("rhoella-cldr").join("data");
            if dir.join("manifest.json").is_file() {
                return dir;
            }
        }
        panic!(
            "the rhoella-cldr data package is required for the CLDR plural tests; \
             point RHOELLA_CLDR_DATA at its data directory"
        );
    })
    .clone()
}

fn eval(pattern: &str, locale: &str, n: &str) -> String {
    rhoella::cldr_data::set_data_dir(Some(cldr_data()));
    let mut labels = HashMap::new();
    labels.insert("_locale".into(), locale.into());
    labels.insert("msg".into(), pattern.into());
    let b = kaleidl::Bindings {
        n: Some(n.into()),
        pn: None,
        h: None,
        parent: None,
        self_: None,
        labels: &labels,
    };
    resolve_message("{msg}", &b).unwrap()
}

#[test]
fn russian_cardinal_plurals() {
    let p = "{ $n -> [one] { $n } пункт [few] { $n } пункта *[many] { $n } пунктов }";
    assert_eq!(eval(p, "ru", "1"), "1 пункт");
    assert_eq!(eval(p, "ru", "2"), "2 пункта");
    assert_eq!(eval(p, "ru", "5"), "5 пунктов");
    assert_eq!(eval(p, "ru", "11"), "11 пунктов");
    assert_eq!(eval(p, "ru", "12"), "12 пунктов");
    assert_eq!(eval(p, "ru", "21"), "21 пункт");
    assert_eq!(eval(p, "ru", "22"), "22 пункта");
    assert_eq!(eval(p, "ru", "25"), "25 пунктов");
}

#[test]
fn arabic_six_cldr_categories() {
    let p =
        "{ $n -> [zero] 0-z [one] 1-o [two] 2-t [few] { $n }-f [many] { $n }-m *[other] { $n }-x }";
    assert_eq!(eval(p, "ar", "0"), "0-z");
    assert_eq!(eval(p, "ar", "1"), "1-o");
    assert_eq!(eval(p, "ar", "2"), "2-t");
    assert_eq!(eval(p, "ar", "3"), "3-f");
    assert_eq!(eval(p, "ar", "10"), "10-f");
    assert_eq!(eval(p, "ar", "11"), "11-m");
    assert_eq!(eval(p, "ar", "99"), "99-m");
    assert_eq!(eval(p, "ar", "100"), "100-x");
    assert_eq!(eval(p, "ar", "103"), "103-f");
}

#[test]
fn exact_match_precedes_plural_category() {
    let p = "{ $n -> [1] first [one] { $n } item *[other] { $n } items }";
    assert_eq!(eval(p, "ru", "1"), "first");
    assert_eq!(eval(p, "ru", "21"), "21 item");
    assert_eq!(eval(p, "ru", "5"), "5 items");
}

#[test]
fn english_default_locale_when_omitted() {
    rhoella::cldr_data::set_data_dir(Some(cldr_data()));
    let mut labels = HashMap::new();
    labels.insert(
        "msg".into(),
        "{ $n -> [one] { $n } clause *[other] { $n } clauses }".into(),
    );
    let b1 = kaleidl::Bindings {
        n: Some("1".into()),
        pn: None,
        h: None,
        parent: None,
        self_: None,
        labels: &labels,
    };
    let b2 = kaleidl::Bindings {
        n: Some("2".into()),
        pn: None,
        h: None,
        parent: None,
        self_: None,
        labels: &labels,
    };
    assert_eq!(resolve_message("{msg}", &b1).unwrap(), "1 clause");
    assert_eq!(resolve_message("{msg}", &b2).unwrap(), "2 clauses");
}
