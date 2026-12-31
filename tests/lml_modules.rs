//! LML modules from an in-memory file map (kaleidl/kaleidl-rs#154):
//! `load_lml_with_imports(source, base_path, files)` resolves `import`
//! paths relative to the importing file's directory with the semantics
//! of the filesystem loaders (`load_lml_file`, `load_lml_with_base`):
//! depth-first in file order, a diamond loads once, a cycle is an
//! error, `override` replaces an instance in place, and missing,
//! absolute or escaping paths are errors.

use std::collections::HashMap;

use kaleidl::{load_lml, load_lml_file, load_lml_with_imports, profile_to_lml};

fn vectors() -> String {
    format!("{}/vectors", env!("CARGO_MANIFEST_DIR"))
}

fn read(path: &str) -> String {
    std::fs::read_to_string(path).unwrap_or_else(|err| panic!("{path}: {err}"))
}

fn files(entries: &[(&str, &str)]) -> HashMap<String, String> {
    entries
        .iter()
        .map(|(path, source)| (path.to_string(), source.to_string()))
        .collect()
}

#[test]
fn the_modules_vector_composes_from_the_import_map() {
    let dir = format!("{}/profiles/modules", vectors());
    let base = read(&format!("{dir}/base.lml"));
    let child = read(&format!("{dir}/child.lml"));
    let flat = read(&format!("{dir}/child.flat.lml"));
    let map = files(&[("base.lml", &base), ("child.lml", &child)]);

    let profile = load_lml_with_imports(&child, ".", &map).expect("modules compose");
    assert_eq!(
        profile,
        load_lml_file(&format!("{dir}/child.lml")).expect("file loader")
    );
    assert_eq!(profile, load_lml(&flat).expect("flattened twin"));
    assert_eq!(
        load_lml(&profile_to_lml(&profile).unwrap()).unwrap(),
        profile
    );
}

#[test]
fn a_cycle_is_an_error_and_missing_escaping_and_absolute_paths_are_refused() {
    let cyclic = files(&[
        ("a.lml", "import \"b.lml\"\n"),
        ("b.lml", "import \"a.lml\"\n"),
    ]);
    let err = load_lml_with_imports("import \"a.lml\"\n", ".", &cyclic).unwrap_err();
    assert!(err.to_string().contains("import cycle"), "{err}");

    let err = load_lml_with_imports("import \"absent.lml\"\n", ".", &HashMap::new()).unwrap_err();
    assert!(err.to_string().contains("absent.lml"), "{err}");

    let err = load_lml_with_imports("import \"/etc/passwd\"\n", ".", &HashMap::new()).unwrap_err();
    assert!(err.to_string().contains("absolute"), "{err}");

    let err =
        load_lml_with_imports("import \"../outside.lml\"\n", ".", &HashMap::new()).unwrap_err();
    assert!(
        err.to_string().contains("escapes the base directory"),
        "{err}"
    );
}
