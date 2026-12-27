//! Benchmark harness for the kaleidl-rs core (kaleidl/kaleidl-rs#78).
//!
//! Usage: bench [--iterations N] [--filter SUBSTRING]
//!
//! Walks the testsuite vectors and prints one Markdown table of mean
//! timings in microseconds per run (3 warm-up runs, then `--iterations`
//! timed runs, default 20):
//!
//! * YAML load — `load_profile` on the `.yaml` realization
//! * LML load — `load_profile` on the `.lml` realization (the SSOT, the
//!   parsanol grammar)
//! * compiled load — `load_profile_compiled` on the profile compiled
//!   once by `profile_to_compiled` (kaleidl/kaleidl-rs#86): the cache
//!   form, no grammar
//! * engine + label — `Engine::new(profile.clone(), labels.clone())`
//!   followed by `label(&tree)` on a fresh engine, so one case is
//!   labelled per run like a real caller
//! * total YAML / total LML — the whole path from the source text
//!
//! No new dependencies: the clock is `std::time::Instant`, the document
//! parser is the crate's `serde_json`.

use std::collections::HashMap;
use std::time::Instant;

struct Case {
    profile: &'static str,
    document: &'static str,
    labels: Option<&'static str>,
}

/// The testsuite vector sets (the same pairing as tests/golden_parity.rs).
const CASES: &[Case] = &[
    Case {
        profile: "iso_iec_label_style",
        document: "golden-tree.json",
        labels: None,
    },
    Case {
        profile: "iso_iec_label_style",
        document: "multi-annex-tree.json",
        labels: None,
    },
    Case {
        profile: "iso_iec_label_style",
        document: "list-levels-tree.json",
        labels: None,
    },
    Case {
        profile: "iso_iec_label_style",
        document: "directives-rules-tree.json",
        labels: None,
    },
    Case {
        profile: "vocab-label-style",
        document: "vocab-tree.json",
        labels: None,
    },
    Case {
        profile: "vocab-label-style",
        document: "vocab-tree.json",
        labels: Some("labels-fr.json"),
    },
    Case {
        profile: "mn112a-label-style",
        document: "mn112a-tree.json",
        labels: None,
    },
    Case {
        profile: "mn112a-label-style",
        document: "mn112a-tree.json",
        labels: Some("labels-fr.json"),
    },
    Case {
        profile: "mn112-sequences",
        document: "sequences-tree.json",
        labels: None,
    },
    Case {
        profile: "sequence_zoo_label_style",
        document: "zoo-tree.json",
        labels: None,
    },
    Case {
        profile: "gb_2020_label_style",
        document: "gb-tree.json",
        labels: None,
    },
    Case {
        profile: "gb_2020_label_style",
        document: "gb-terms-tree.json",
        labels: None,
    },
    Case {
        profile: "jis_2019_label_style",
        document: "jis-tree.json",
        labels: None,
    },
    Case {
        profile: "iso_iec_label_style",
        document: "explicit-number-tree.json",
        labels: None,
    },
    Case {
        profile: "numerals_2_label_style",
        document: "numerals-2-tree.json",
        labels: None,
    },
    Case {
        profile: "chinese_ledger_financial_label_style",
        document: "ledger-financial-tree.json",
        labels: None,
    },
    Case {
        profile: "i18n_sota_label_style",
        document: "i18n-sota-tree.json",
        labels: Some("i18n-sota-labels.json"),
    },
    Case {
        profile: "cldr_plurals_label_style",
        document: "cldr-plurals-tree.json",
        labels: Some("cldr-plurals-labels.json"),
    },
    Case {
        profile: "mixed_join_label_style",
        document: "mixed-join-tree.json",
        labels: None,
    },
    Case {
        profile: "parent_separator_label_style",
        document: "parent-separator-tree.json",
        labels: None,
    },
];

fn parse_element(value: &serde_json::Value) -> kaleidl::Element {
    kaleidl::Element {
        etype: value["type"].as_str().unwrap_or("").to_string(),
        id: value["id"].as_str().unwrap_or("").to_string(),
        context: value["context"].as_str().map(str::to_string),
        definition: value["definition"].as_str().map(str::to_string),
        number: value["number"].as_str().map(str::to_string),
        children: value["children"]
            .as_array()
            .map(|a| a.iter().map(parse_element).collect())
            .unwrap_or_default(),
    }
}

fn count_elements(element: &kaleidl::Element) -> usize {
    1 + element.children.iter().map(count_elements).sum::<usize>()
}

fn fail(message: &str) -> ! {
    eprintln!("bench: {message}");
    std::process::exit(2);
}

/// Mean microseconds per run of `f`: 3 warm-up runs, then `iterations`
/// timed runs.
fn mean_us<F: FnMut()>(iterations: usize, mut f: F) -> f64 {
    for _ in 0..3 {
        f();
    }
    let start = Instant::now();
    for _ in 0..iterations {
        f();
    }
    start.elapsed().as_secs_f64() * 1e6 / iterations as f64
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut iterations = 20usize;
    let mut filter: Option<String> = None;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--iterations" => {
                let Some(value) = args.get(i + 1) else {
                    fail("--iterations needs a value");
                };
                iterations = value
                    .parse()
                    .unwrap_or_else(|_| fail(&format!("not a number: {value}")));
                if iterations == 0 {
                    fail("--iterations must be at least 1");
                }
                i += 2;
            }
            "--filter" => {
                let Some(value) = args.get(i + 1) else {
                    fail("--filter needs a value");
                };
                filter = Some(value.clone());
                i += 2;
            }
            other => fail(&format!("unknown option {other}")),
        }
    }

    let vectors = format!("{}/vectors", env!("CARGO_MANIFEST_DIR"));
    println!("| vector | elements | YAML load (µs) | LML load (µs) | compiled load (µs) | engine + label (µs) | total YAML (µs) | total LML (µs) |");
    println!("| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |");
    let (mut sum_engine, mut sum_total_yaml, mut sum_total_lml, mut rows) = (0.0, 0.0, 0.0, 0usize);
    for case in CASES {
        let label = format!("{} → {}", case.profile, case.document);
        if filter.as_ref().is_some_and(|f| !label.contains(f.as_str())) {
            continue;
        }
        let yaml_path = format!("{vectors}/profiles/{}.yaml", case.profile);
        let lml_path = format!("{vectors}/profiles/{}.lml", case.profile);
        let document_text =
            std::fs::read_to_string(format!("{vectors}/documents/{}", case.document))
                .unwrap_or_else(|err| fail(&format!("cannot read {}: {err}", case.document)));
        let document: serde_json::Value = serde_json::from_str(&document_text)
            .unwrap_or_else(|err| fail(&format!("{}: {err}", case.document)));
        let tree = parse_element(&document["root"]);
        let labels: HashMap<String, String> = match case.labels {
            Some(name) => {
                let text = std::fs::read_to_string(format!("{vectors}/documents/{name}"))
                    .unwrap_or_else(|err| fail(&format!("cannot read {name}: {err}")));
                serde_json::from_str(&text).unwrap_or_else(|err| fail(&format!("{name}: {err}")))
            }
            None => HashMap::new(),
        };
        let profile_yaml = kaleidl::load_profile(&yaml_path)
            .unwrap_or_else(|err| fail(&format!("{yaml_path}: {err}")));
        let profile_lml = kaleidl::load_profile(&lml_path)
            .unwrap_or_else(|err| fail(&format!("{lml_path}: {err}")));
        let compiled = kaleidl::profile_to_compiled(&profile_lml)
            .unwrap_or_else(|err| fail(&format!("{lml_path}: compile failed: {err}")));

        let yaml_us = mean_us(iterations, || {
            let profile = kaleidl::load_profile(&yaml_path).unwrap();
            std::hint::black_box(&profile);
        });
        let lml_us = mean_us(iterations, || {
            let profile = kaleidl::load_profile(&lml_path).unwrap();
            std::hint::black_box(&profile);
        });
        let compiled_us = mean_us(iterations, || {
            let profile = kaleidl::load_profile_compiled(&compiled).unwrap();
            std::hint::black_box(&profile);
        });
        let engine_label_us = mean_us(iterations, || {
            let mut engine = kaleidl::Engine::new(profile_yaml.clone(), labels.clone()).unwrap();
            engine.label(&tree).unwrap();
            std::hint::black_box(engine.result().label_for(&tree));
        });
        let total_yaml_us = mean_us(iterations, || {
            let profile = kaleidl::load_profile(&yaml_path).unwrap();
            let mut engine = kaleidl::Engine::new(profile, labels.clone()).unwrap();
            engine.label(&tree).unwrap();
            std::hint::black_box(engine.result().label_for(&tree));
        });
        let total_lml_us = mean_us(iterations, || {
            let profile = kaleidl::load_profile(&lml_path).unwrap();
            let mut engine = kaleidl::Engine::new(profile, labels.clone()).unwrap();
            engine.label(&tree).unwrap();
            std::hint::black_box(engine.result().label_for(&tree));
        });
        println!(
            "| {label} | {} | {yaml_us:.1} | {lml_us:.1} | {compiled_us:.1} | {engine_label_us:.1} | {total_yaml_us:.1} | {total_lml_us:.1} |",
            count_elements(&tree)
        );
        sum_engine += engine_label_us;
        sum_total_yaml += total_yaml_us;
        sum_total_lml += total_lml_us;
        rows += 1;
    }
    if rows > 0 {
        println!(
            "| **mean** | | | | | {:.1} | {:.1} | {:.1} |",
            sum_engine / rows as f64,
            sum_total_yaml / rows as f64,
            sum_total_lml / rows as f64
        );
    }
}
