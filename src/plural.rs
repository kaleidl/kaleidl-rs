//! CLDR cardinal plural categories for Fluent selector keys.
//!
//! Integer operands only (label counters). Fractional values and unknown
//! locales yield no category, so the selector falls through to its default
//! variant. Rules follow CLDR's cardinal plural rules for the languages
//! whose numbering traditions the engine ships, plus the plural-rich
//! European and Arabic families.

/// The CLDR cardinal plural category of a non-negative integer in the
/// given locale, or None when the value is not an integer or the locale
/// has no rule here.
pub fn plural_category(locale: &str, value: &str) -> Option<&'static str> {
    let n: u64 = value.parse().ok()?;
    let lang = locale
        .split(['-', '_'])
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();
    Some(match lang.as_str() {
        // No number distinction.
        "ja" | "zh" | "ko" | "th" | "vi" | "id" | "ms" | "my" | "km" | "lo" | "bo" | "jv" => {
            "other"
        }
        // one = 0 or 1.
        "fr" | "ff" | "hy" | "kab" | "ak" | "ln" | "mg" | "pa" | "si" | "hi" | "bn" | "gu"
        | "fil" | "tl" => {
            if n == 0 || n == 1 { "one" } else { "other" }
        }
        // East Slavic + Serbo-Croatian.
        "ru" | "uk" | "be" | "sr" | "hr" | "bs" | "sh" => slavic(n),
        "pl" => polish(n),
        "cs" | "sk" => {
            if n == 1 {
                "one"
            } else if (2..=4).contains(&n) {
                "few"
            } else {
                "other"
            }
        }
        "sl" => match n % 100 {
            1 => "one",
            2 => "two",
            3 | 4 => "few",
            _ => "other",
        },
        "lt" => {
            let (m10, m100) = (n % 10, n % 100);
            if m10 == 1 && !(11..=19).contains(&m100) {
                "one"
            } else if (2..=9).contains(&m10) && !(11..=19).contains(&m100) {
                "few"
            } else {
                "other"
            }
        }
        "lv" => {
            let (m10, m100) = (n % 10, n % 100);
            if m10 == 1 && m100 != 11 {
                "one"
            } else if m10 == 0 || (11..=19).contains(&m100) {
                "zero"
            } else {
                "other"
            }
        }
        "ro" | "mo" => {
            if n == 1 {
                "one"
            } else if n == 0 || (1..=19).contains(&(n % 100)) {
                "few"
            } else {
                "other"
            }
        }
        "ga" => match n {
            1 => "one",
            2 => "two",
            3..=6 => "few",
            7..=10 => "many",
            _ => "other",
        },
        "gd" => match n {
            1 | 11 => "one",
            2 | 12 => "two",
            3..=10 | 13..=19 => "few",
            _ => "other",
        },
        "cy" => match n {
            0 => "zero",
            1 => "one",
            2 => "two",
            3 => "few",
            6 => "many",
            _ => "other",
        },
        "is" => {
            if n % 10 == 1 && n % 100 != 11 { "one" } else { "other" }
        }
        "mk" => {
            if n % 10 == 1 && n != 11 { "one" } else { "other" }
        }
        "mt" => {
            let m100 = n % 100;
            if n == 1 {
                "one"
            } else if n == 0 || (2..=10).contains(&m100) {
                "few"
            } else if (11..=19).contains(&m100) {
                "many"
            } else {
                "other"
            }
        }
        "he" | "iw" => {
            if n == 1 {
                "one"
            } else if n == 2 {
                "two"
            } else if n != 0 && n.is_multiple_of(10) {
                "many"
            } else {
                "other"
            }
        }
        "ar" | "ars" => {
            let m100 = n % 100;
            if n == 0 {
                "zero"
            } else if n == 1 {
                "one"
            } else if n == 2 {
                "two"
            } else if (3..=10).contains(&m100) {
                "few"
            } else if (11..=99).contains(&m100) {
                "many"
            } else {
                "other"
            }
        }
        // one = exactly 1.
        "en" | "de" | "nl" | "sv" | "da" | "no" | "nb" | "nn" | "fi" | "et" | "hu" | "tr"
        | "el" | "es" | "it" | "pt" | "ca" | "eu" | "gl" | "bg" | "sq" | "ka" | "af" | "sw"
        | "zu" | "xh" => {
            if n == 1 { "one" } else { "other" }
        }
        _ => return None,
    })
}

/// Russian-type: one (…1 except …11), few (…2–4 except …12–14), many (the rest).
fn slavic(n: u64) -> &'static str {
    let (m10, m100) = (n % 10, n % 100);
    if m10 == 1 && m100 != 11 {
        "one"
    } else if (2..=4).contains(&m10) && !(12..=14).contains(&m100) {
        "few"
    } else {
        "many"
    }
}

fn polish(n: u64) -> &'static str {
    let (m10, m100) = (n % 10, n % 100);
    if n == 1 {
        "one"
    } else if (2..=4).contains(&m10) && !(12..=14).contains(&m100) {
        "few"
    } else {
        "many"
    }
}
