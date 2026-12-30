//! Profile lint (kaleidl/kaleidl-rs#101): the findings a reviewer wants
//! before a profile ships — dead instances, contexts no labeller labels
//! in, labellers without a template, duplicate labeller ids, sequences
//! shadowing a built-in.
//!
//! Usage: lint <profile.lml|profile.yaml> [--format text|json|sarif] [--sarif]
//!
//! Text output: one finding per line, `severity\tcode\tinstance\tmessage`;
//! `--format json` prints the findings array; `--format sarif` (or
//! `--sarif`) prints the SARIF 2.1.0 document projected through Precono.
//! Exit 0 when no `error` finding was reported, 1 when one was.

fn main() {
    let mut format = "text".to_string();
    let mut path: Option<String> = None;
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--format" => format = args.next().unwrap_or_default(),
            "--sarif" => format = "sarif".to_string(),
            other => path = Some(other.to_string()),
        }
    }
    let Some(path) = path else {
        eprintln!("usage: lint <profile.lml|profile.yaml> [--format text|json|sarif] [--sarif]");
        std::process::exit(2);
    };
    let profile = match kaleidl::load_profile(&path) {
        Ok(profile) => profile,
        Err(err) => {
            eprintln!("{path}: {err}");
            std::process::exit(1);
        }
    };
    let findings = kaleidl::lint(&profile);
    match format.as_str() {
        "json" => println!(
            "{}",
            serde_json::to_string(&findings).unwrap_or_else(|err| format!("{{\"error\":{err:?}}}"))
        ),
        "sarif" => {
            let sarif = kaleidl::lint_sarif(&profile);
            println!(
                "{}",
                serde_json::to_string(&sarif)
                    .unwrap_or_else(|err| format!("{{\"error\":{err:?}}}"))
            );
        }
        _ => {
            for finding in &findings {
                println!(
                    "{}\t{}\t{}\t{}",
                    finding.severity,
                    finding.code,
                    finding.instance.as_deref().unwrap_or(""),
                    finding.message
                );
            }
        }
    }
    if findings.iter().any(|finding| finding.severity == "error") {
        std::process::exit(1);
    }
}
