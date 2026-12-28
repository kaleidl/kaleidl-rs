//! Benchmark harness for the kaleidl-rs core (kaleidl/kaleidl-rs#78).
//!
//! Usage: bench [--iterations N] [--filter SUBSTRING] [--relabel]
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
//! `--relabel` prints the incremental-relabel table instead
//! (kaleidl/kaleidl-rs#91): the 200-clause synthetic standard of
//! kaleidl-testsuite `tools/bench-external.sh`, labeled in full and
//! then edited one subtree at a time through `Session::relabel`, by how
//! far the edit's labels reach under the ISO/IEC style — a subclause
//! appended to one clause (numbered within its clause: only the subtree
//! changes), a figure appended to one clause (figures number per
//! document: every later figure moves) and a clause inserted at the
//! document root (every later clause and its descendants move). The
//! same document the external benchmark uses, so the number the site
//! quotes is this bin's.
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
        target: value["target"].as_str().map(str::to_string),
        children: value["children"]
            .as_array()
            .map(|a| a.iter().map(parse_element).collect())
            .unwrap_or_default(),
    }
}

fn count_elements(element: &kaleidl::Element) -> usize {
    1 + element.children.iter().map(count_elements).sum::<usize>()
}

fn element(
    etype: &str,
    id: &str,
    context: Option<&str>,
    children: Vec<kaleidl::Element>,
) -> kaleidl::Element {
    kaleidl::Element {
        etype: etype.to_string(),
        id: id.to_string(),
        context: context.map(str::to_string),
        definition: None,
        number: None,
        target: None,
        children,
    }
}

/// The 200-clause synthetic standard of testsuite `tools/bench-external.sh`
/// as the content tree: each clause carries a figure, a table, a note, an
/// ordered list of three items and a subclause; one annex closes it.
fn synthetic_document(clauses: usize) -> kaleidl::Element {
    let mut children: Vec<kaleidl::Element> = (1..=clauses)
        .map(|i| {
            element(
                "clause",
                &format!("c_{i}"),
                Some("ClauseContext"),
                vec![
                    element("figure", &format!("fig_{i}"), None, Vec::new()),
                    element("table", &format!("tab_{i}"), None, Vec::new()),
                    element("note", &format!("note_{i}"), None, Vec::new()),
                    element(
                        "list",
                        &format!("list_{i}"),
                        Some("ListContext"),
                        (1..=3)
                            .map(|n| {
                                element(
                                    "list_item_ordered_level1",
                                    &format!("li_{i}_{n}"),
                                    None,
                                    Vec::new(),
                                )
                            })
                            .collect(),
                    ),
                    element("subclause", &format!("c_{i}_s"), None, Vec::new()),
                ],
            )
        })
        .collect();
    children.push(element(
        "annex",
        "annex_a",
        Some("AnnexContext"),
        vec![
            element("figure", "fig_a1", None, Vec::new()),
            element(
                "clause",
                "annex_a_s",
                Some("AnnexClauseContext"),
                Vec::new(),
            ),
        ],
    ));
    element("document", "doc", Some("DocumentContext"), children)
}

/// The relabel table (kaleidl/kaleidl-rs#91): the 200-clause document
/// of the external benchmark, full label vs three relabels of one
/// subtree — a subclause appended to a clause (only the subtree
/// changes), a figure appended to a clause (the later figures renumber)
/// and a clause inserted at the document root (the following clauses
/// renumber).
fn relabel_table(iterations: usize) {
    let vectors = format!("{}/vectors", env!("CARGO_MANIFEST_DIR"));
    let profile = kaleidl::load_profile(&format!("{vectors}/profiles/iso_iec_label_style.yaml"))
        .unwrap_or_else(|err| fail(&format!("iso_iec_label_style.yaml: {err}")));
    const CLAUSES: usize = 200;
    let tree = synthetic_document(CLAUSES);
    let elements = count_elements(&tree);

    // The two edits of one clause: a subclause appended (numbered within
    // its clause, so nothing outside the subtree moves) and a figure
    // appended (figures number per document, so every later figure
    // moves). Alternated so each relabel of a clause changes it back.
    let edited_clause = |index: usize, figure: bool| {
        let mut clause = tree.children[index].clone();
        let (etype, id) = if figure {
            ("figure", format!("fig_extra_{index}"))
        } else {
            ("subclause", format!("c_{index}_extra"))
        };
        clause.children.push(element(etype, &id, None, Vec::new()));
        clause
    };

    // A clause inserted at the document root: every following clause's
    // number (and its hierarchical labels) moves.
    let with_inserted = |insert: bool| {
        let mut root = tree.clone();
        if insert {
            let mut children = root.children.clone();
            children.insert(
                CLAUSES / 2,
                element("clause", "c_inserted", Some("ClauseContext"), Vec::new()),
            );
            root.children = children;
        }
        root
    };

    let full_us = mean_us(iterations, || {
        let mut engine = kaleidl::Engine::new(profile.clone(), HashMap::new()).unwrap();
        engine.label(&tree).unwrap();
        std::hint::black_box(engine.result());
    });

    let mut session = kaleidl::Session::label(profile.clone(), HashMap::new(), tree.clone())
        .unwrap_or_else(|err| fail(&format!("session label failed: {err}")));
    // Each clause is relabeled with the edit and then with the clause
    // as it was, so every relabel changes the counters back.
    let mut subclause_counter = 0usize;
    let subclause_us = mean_us(iterations, || {
        let index = subclause_counter / 2 % CLAUSES;
        let figure = subclause_counter.is_multiple_of(2);
        subclause_counter += 1;
        let clause = if figure {
            edited_clause(index, false)
        } else {
            tree.children[index].clone()
        };
        session.relabel(&[index], clause).unwrap();
    });
    let mut figure_counter = 0usize;
    let figure_us = mean_us(iterations, || {
        let index = figure_counter / 2 % CLAUSES;
        let figure = figure_counter.is_multiple_of(2);
        figure_counter += 1;
        let clause = if figure {
            edited_clause(index, true)
        } else {
            tree.children[index].clone()
        };
        session.relabel(&[index], clause).unwrap();
    });
    let mut insert_counter = 0usize;
    let insert_us = mean_us(iterations, || {
        insert_counter += 1;
        let root = with_inserted(insert_counter.is_multiple_of(2));
        session.relabel(&[], root).unwrap();
    });
    drop(session);

    println!("| document | elements | full label (µs) | relabel: a subclause appended to one clause (µs) | relabel: a figure appended to one clause (µs) | relabel: a clause inserted at the root (µs) |");
    println!("| --- | ---: | ---: | ---: | ---: | ---: |");
    println!(
        "| synthetic standard, {CLAUSES} clauses | {elements} | {full_us:.1} | {subclause_us:.1} | {figure_us:.1} | {insert_us:.1} |"
    );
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
    let mut relabel = false;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--relabel" => {
                relabel = true;
                i += 1;
            }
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

    if relabel {
        relabel_table(iterations);
        return;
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
