// Flatten an LML module: load the profile (its imports are resolved)
// and print the canonical LML of the composed instance list.
//
//   cargo run --example flatten -- <profile.lml>
use std::env;

fn main() {
    let path = env::args().nth(1).expect("usage: flatten <profile.lml>");
    let profile = kaleidl::load_profile(&path).expect("profile loads");
    print!(
        "{}",
        kaleidl::profile_to_lml(&profile).expect("profile serializes")
    );
}
