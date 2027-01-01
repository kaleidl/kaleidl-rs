# Container image for the `kaleidl` CLI (kaleidl/kaleidl-rs#169).
#
# Stage 1 compiles the release binary from source on the stable Rust
# toolchain. Cargo.lock is gitignored in this repository, so the build
# resolves the current compatible dependency versions and does not pass
# --locked.
#
# Stage 2 is debian:bookworm-slim with the CA trust store and the single
# `kaleidl` binary: the convention and flavor catalogues are embedded in
# the binary, and profiles, documents and output need no other runtime
# files. The optional rhoella-cldr data package is not bundled — mount it
# and set RHOELLA_CLDR_DATA when a profile uses CLDR plural-category
# selectors.

FROM rust:1-bookworm@sha256:2c873f08f668851095c2df73442a1a3097ba696d5a3ad46b05b52b69cf6b2e19 AS build

WORKDIR /build

COPY Cargo.toml ./
COPY src ./src

ENV CARGO_PROFILE_RELEASE_STRIP=symbols

RUN cargo build --release --bin kaleidl

FROM debian:bookworm-slim@sha256:8fc23199a66929a35c183c2592c022cd5a99f07fd512fc0e1b9cee4b7329fe2c AS runtime

ARG VERSION=0.0.0

LABEL org.opencontainers.image.source="https://github.com/kaleidl/kaleidl-rs" \
      org.opencontainers.image.url="https://www.kaleidl.org" \
      org.opencontainers.image.documentation="https://www.kaleidl.org/guide" \
      org.opencontainers.image.title="kaleidl" \
      org.opencontainers.image.description="Declarative document labeling and numbering engine (MN 112 / LADL): clauses, annexes, figures, tables, notes, cross-references" \
      org.opencontainers.image.licenses="MIT" \
      org.opencontainers.image.version="${VERSION}"

RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates \
    && rm -rf /var/lib/apt/lists/* \
    && groupadd --system --gid 65532 kaleidl \
    && useradd --system --uid 65532 --gid kaleidl --home-dir /work --shell /usr/sbin/nologin kaleidl \
    && mkdir -p /work \
    && chown 65532:65532 /work

COPY --from=build /build/target/release/kaleidl /usr/local/bin/kaleidl

USER 65532:65532
WORKDIR /work

ENTRYPOINT ["kaleidl"]
