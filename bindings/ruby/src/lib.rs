//! Gem root of `kaleidl-ruby`: packaging plus a re-export of the
//! compiled extension crate (the magnus extension lives at
//! `ext/kaleidl_ruby`, the standard rb-sys gem layout that
//! `gem install kaleidl-ruby` compiles). The parity tests drive the
//! extension's Rust surface through this facade.

pub use kaleidl_ruby;
