# Build image for every NORAS Rust crate: static musl binaries that run in any container.
FROM rust:1.91-slim-bookworm
RUN apt-get update && apt-get install -y --no-install-recommends musl-tools pkg-config ca-certificates \
    && rm -rf /var/lib/apt/lists/* && rustup target add x86_64-unknown-linux-musl \
    && rustup component add clippy rustfmt
ENV CARGO_TARGET_DIR=/target
WORKDIR /src
