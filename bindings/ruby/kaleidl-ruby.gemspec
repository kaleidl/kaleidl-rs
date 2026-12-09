# frozen_string_literal: true

require_relative "lib/kaleidl/version"

Gem::Specification.new do |spec|
  spec.name = "kaleidl-ruby"
  spec.version = Kaleidl::VERSION
  spec.authors = ["kaleidl"]
  spec.summary = "MN 112 labeling engine (Ruby bindings over the Rust kaleidl engine)"
  spec.description = <<~DESC
    Ruby bindings for kaleidl-rs, the Rust port of the MN 112 labeling
    engine. The extension (magnus/rb-sys) exposes Kaleidl::Native:
    profile loading, Engine.label over content trees, sequence
    evaluation and the MN 112 default sequence registry.
  DESC
  spec.homepage = "https://github.com/kaleidl/kaleidl-rs"
  spec.license = "MIT"
  spec.required_ruby_version = ">= 3.1"

  spec.metadata["homepage_uri"] = spec.homepage
  spec.metadata["source_code_uri"] = spec.homepage

  # The extension crate and its sources travel with the gem so
  # `gem install kaleidl-ruby` compiles it via the rb-sys compile task.
  # Locally compiled artifacts (the rb-sys compile task output) are
  # not source and never ship in the gem.
  spec.files = Dir["lib/**/*", "ext/**/*", "src/**/*"]
    .reject { |file| file.end_with?(".bundle", ".so", ".dylib") } +
    %w[Cargo.toml Rakefile kaleidl-ruby.gemspec]
  spec.bindir = "exe"
  spec.executables = []
  spec.require_paths = ["lib"]
  spec.extensions = ["ext/kaleidl_ruby/extconf.rb"]

  spec.add_development_dependency "rake", ">= 13"
  spec.add_development_dependency "rb_sys", "~> 0.9"
end
