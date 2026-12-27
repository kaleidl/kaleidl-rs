//! Coverage-guided fuzzing of the LML loader (kaleidl/kaleidl-testsuite#96).
//!
//! Any bytes are fair input: a failure to parse is a Result, never a
//! panic. A profile that does parse must serialize to canonical LML
//! that parses back to the same profile (the realization round trip).
#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let Ok(text) = std::str::from_utf8(data) else {
        return;
    };
    let Ok(profile) = kaleidl::load_lml(text) else {
        return;
    };
    // A profile the canonical writer refuses (a YAML realization may
    // carry a null-valued attribute the LML syntax cannot spell) is a
    // known asymmetry, not a crash; one that serializes must round-trip.
    let Ok(rendered) = kaleidl::profile_to_lml(&profile) else {
        return;
    };
    let reparsed = kaleidl::load_lml(&rendered).expect("the canonical LML parses back");
    let again = kaleidl::profile_to_lml(&reparsed).expect("it serializes again");
    assert_eq!(rendered, again, "the LML realization round-trips");
});
