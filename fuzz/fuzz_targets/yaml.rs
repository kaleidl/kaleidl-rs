//! Coverage-guided fuzzing of the YAML realization loader
//! (kaleidl/kaleidl-testsuite#96): any bytes may be offered, a refusal
//! is a Result, and a profile that loads must survive the LML round trip.
#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let Ok(text) = std::str::from_utf8(data) else {
        return;
    };
    let Ok(profile) = kaleidl::load_yaml(text) else {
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
